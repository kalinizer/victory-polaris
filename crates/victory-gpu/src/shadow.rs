//! Host copies of title buffers (decision 0007, step 3 and "Copies of title
//! memory"). Title buffers are title memory, which the host GPU cannot
//! read, so a buffer a draw uses gets a persistent host buffer of its size
//! on first use (system memory shaders may also write), and the ranges each
//! submission reads (vertex, index and constant data, buffer views) are
//! brought up to date from title memory before it runs: the 64 KiB pages
//! the title wrote since they were last copied ([`crate::watch`]: read-only
//! guards and the runtime's reports), all of it where the memory is not the
//! runtime's. A title GPU address inside the buffer is the same offset
//! in its copy. Ranges shaders write go back to title memory after the
//! submission ([`Shadow::gpu_writes`]).
//!
//! The ranges brought up to date are those draws are known to read (vertex
//! and index buffer views, constant buffers in tables, root descriptors,
//! buffer views in tables) and, for shaders that index the heap
//! themselves, every buffer range the heap's views reach
//! (`crate::bindless`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, RwLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use crate::host::{HostList, host};
use crate::watch::PAGE;

/// A title buffer's host copy.
pub(crate) struct Shadow {
    pub(crate) buffer: ID3D12Resource,
    data: *mut u8,
    gpu: u64,
    /// Where the title buffer starts and how long it is.
    start: u64,
    len: u64,
    /// The pages changed since the copy took them (none: the memory is not
    /// the runtime's, copied whole each time).
    tracked: Option<crate::watch::Tracked>,
    /// Ranges shaders of a submission not yet copied back may be writing:
    /// title memory there is older than the copy.
    pending: Mutex<std::collections::HashSet<(usize, usize)>>,
    /// The copy's bytes before the submission ran where its shaders write:
    /// what the GPU wrote differs. Disjoint segments (offset, bytes) in
    /// order, and the 64 KiB pieces (by title address) already compared.
    before: Mutex<Snapshot>,
    /// Its first bit in the buffer views' written-pages bitmap, one per
    /// 64 KiB title page it touches (tracked memory only): writes through
    /// views of it are marked there ([`Shadow::mark_entry`]).
    marks: Option<u32>,
    /// Last use, in milliseconds ([`crate::host::now_ms`]). A registered
    /// buffer's copy is not its registration: a cold one that no view, list
    /// or pending write holds is given back under memory pressure and made
    /// again on the next look ([`release_unused_buffers`]).
    used: std::sync::atomic::AtomicU64,
}

/// Snapshot segments (offset, bytes) and the pieces compared.
type Snapshot = (Vec<(usize, Vec<u8>)>, std::collections::HashSet<usize>);

/// Snapshot memory kept for reuse (already touched, so no page faults).
static POOL: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

/// An empty buffer with room for `n` bytes, from the pool if it has one.
fn pooled(n: usize) -> Vec<u8> {
    let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let fit = pool
        .iter()
        .enumerate()
        .filter(|(_, v)| v.capacity() >= n)
        .min_by_key(|(_, v)| v.capacity())
        .map(|(i, _)| i);
    let mut v = match fit {
        Some(i) => pool.swap_remove(i),
        None => Vec::with_capacity(n),
    };
    v.clear();
    v
}

/// Returns a snapshot buffer to the pool, which keeps the largest up to
/// [`POOL_BYTES`] in all: a world submission snapshots several copies, and
/// fresh buffers cost a page fault per 4 KiB touched (millions per frame).
fn give_back(v: Vec<u8>) {
    let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
    pool.push(v);
    pool.sort_by_key(|v| std::cmp::Reverse(v.capacity()));
    let mut total = 0;
    let limit = pool_bytes();
    pool.retain(|v| {
        total += v.capacity();
        total <= limit
    });
}

/// Snapshot memory kept for reuse. 2 GiB of permanently-touched pages is
/// too much on a 16 GB machine; the world only snapshots ~100 MB a frame.
/// `VICTORY_SNAPSHOT_POOL_MIB` overrides it (0 disables reuse).
fn pool_bytes() -> usize {
    static BYTES: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *BYTES.get_or_init(|| {
        std::env::var("VICTORY_SNAPSHOT_POOL_MIB")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .unwrap_or(512)
            .saturating_mul(1 << 20)
    })
}

/// Default `(min_mb, max_mb)` from the adapter's local VRAM budget. Unknown
/// or `<= 12 GiB` (Polaris 10): `(16, 512)`.
fn default_card_limits_mb(local_vram_budget: Option<u64>) -> (u64, u64) {
    let Some(budget_bytes) = local_vram_budget else {
        return (16, 512);
    };
    let budget_mb = budget_bytes >> 20;
    const TWELVE_GIB_MB: u64 = 12 * 1024;
    const TWENTY_GIB_MB: u64 = 20 * 1024;
    if budget_mb <= TWELVE_GIB_MB {
        (16, 512)
    } else if budget_mb < TWENTY_GIB_MB {
        (4, 2048)
    } else {
        (1, (budget_mb / 4).min(8192))
    }
}

/// Resolve `(min_bytes, max_bytes)` from optional MiB overrides.
fn resolve_card_limits(
    local_vram_budget: Option<u64>,
    min_mb_override: Option<u64>,
    max_mb_override: Option<u64>,
) -> (u64, u64) {
    const MIB: u64 = 1 << 20;
    let (default_min_mb, default_max_mb) = default_card_limits_mb(local_vram_budget);
    let min_bytes = min_mb_override
        .unwrap_or(default_min_mb)
        .saturating_mul(MIB)
        .max(MIB);
    let max_bytes = max_mb_override.unwrap_or(default_max_mb).saturating_mul(MIB);
    (min_bytes, max_bytes)
}

/// Once-per-process limits for host copies of title buffers. In this
/// baseline there is no card-side twin: `max_bytes` caps the bytes of L0 /
/// write-back system-RAM copies instead.
fn card_limits() -> (u64, u64) {
    static LIMITS: std::sync::OnceLock<(u64, u64)> = std::sync::OnceLock::new();
    *LIMITS.get_or_init(|| {
        let env_mb = |name: &str| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.trim().parse::<u64>().ok())
        };
        let vram_budget = host().and_then(|h| h.video_memory()).map(|[budget, ..]| budget);
        // Guard only the sentinel values. No numeric ceiling here: an
        // adapter cap + 512 MB one would refuse the live 4096 MB value and
        // change a working configuration, so it is deliberately not added.
        let max_raw = std::env::var("VICTORY_CARD_BUFFERS_MB").ok();
        let max_mb = match max_raw.as_deref().map(str::trim) {
            Some(v) if v.eq_ignore_ascii_case("unlimited") || v.parse::<u64>() == Ok(0) => {
                tracing::warn!(value = v, "VICTORY_CARD_BUFFERS_MB=0/unlimited refused; using the adapter cap");
                None
            }
            other => other.and_then(|v| v.parse::<u64>().ok()),
        };
        let (mut min_bytes, max_bytes) = resolve_card_limits(
            vram_budget,
            env_mb("VICTORY_CARD_BUFFERS_MIN_MB"),
            max_mb,
        );
        if let Some(kib) = std::env::var("VICTORY_CARD_BUFFERS_MIN_KB")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            && kib > 0
        {
            min_bytes = kib << 10;
        }
        tracing::info!(
            vram_budget_mb = vram_budget.map(|b| b >> 20),
            card_buffers_min_kb = min_bytes >> 10,
            card_buffers_max_mb = max_bytes >> 20,
            "card buffer limits"
        );
        (min_bytes, max_bytes)
    })
}

/// Bytes of live shadow copies.
static SHADOW_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Why a root view found no copy since the last log: its address is outside
/// any of the last 64 title buffers, a registered buffer will not fit the
/// budget, and a loose window will not fit after unused ones are reclaimed.
/// Diagnostics for the dropped draws this tree sees in gameplay (logged in
/// [`log_views`]).
static FIND_OUTSIDE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FIND_BUFFER_BUDGET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FIND_LOOSE_BUDGET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Registered buffers whose copy was refused by the card-buffers budget and
/// whose root view was routed into a bounded loose window instead of a sink
/// (the `VICTORY_ROOT_VIEW_REGISTERED_LOOSE` fix).
static FIND_BUFFER_LOOSE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Why a root view ended at a null raw view, when the code that refused it
/// knows the reason. `Other` is only an explicit `VICTORY_ROOT_VIEW_SINK_MB=0`
/// or a refusal that named no reason: a cause is never inferred from a log.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum NullCause {
    WindowRefused,
    ByteShort,
    Budget,
    Unmapped,
    Other,
}

thread_local! {
    /// The reason this thread's last root-view copy refusal gave. Set at the
    /// refusal sites in [`find_reaching`] and [`loose`], cleared when a lookup
    /// starts and when a null view takes it.
    static NULL_CAUSE: std::cell::Cell<NullCause> =
        const { std::cell::Cell::new(NullCause::Other) };
}

fn note_cause(cause: NullCause) {
    NULL_CAUSE.with(|c| c.set(cause));
}

/// The refusal reason for a null view about to be bound, then clear it.
/// Null views counted since the last `log_views` line, without resetting.
/// The observer samples this once a second for its pressure signal.
pub(crate) fn null_view_count() -> u64 {
    NULL_VIEWS.load(std::sync::atomic::Ordering::Relaxed)
}

pub(crate) fn take_null_cause() -> NullCause {
    NULL_CAUSE.with(|c| c.replace(NullCause::Other))
}

/// Null raw views bound since the last [`log_views`] line, by the reason the
/// fallback gave. The sink pool counts one decision even where two warnings
/// describe it (`root-view sink pool spent` and `a root view has no copy`).
static NULL_VIEWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static NULL_WINDOW_REFUSED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static NULL_BYTE_SHORT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static NULL_BUDGET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static NULL_UNMAPPED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static NULL_OTHER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Counts one null raw view and the reason known at the decision that bound
/// it. Called by the sink pool in [`crate::draw`], never from a log record.
pub(crate) fn note_null_view(cause: NullCause) {
    use std::sync::atomic::Ordering::Relaxed;
    NULL_VIEWS.fetch_add(1, Relaxed);
    match cause {
        NullCause::WindowRefused => NULL_WINDOW_REFUSED.fetch_add(1, Relaxed),
        NullCause::ByteShort => NULL_BYTE_SHORT.fetch_add(1, Relaxed),
        NullCause::Budget => NULL_BUDGET.fetch_add(1, Relaxed),
        NullCause::Unmapped => NULL_UNMAPPED.fetch_add(1, Relaxed),
        NullCause::Other => NULL_OTHER.fetch_add(1, Relaxed),
    };
}

/// Whether a registered buffer refused by the card-buffers budget gets a
/// bounded loose window for its root views instead of a per-address sink
/// (`VICTORY_ROOT_VIEW_REGISTERED_LOOSE`, on by default; `0` restores the
/// baseline sink/null fallback). Also gates the sink arena and fill dedup.
pub(crate) fn registered_loose() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        let on = !matches!(
            std::env::var("VICTORY_ROOT_VIEW_REGISTERED_LOOSE").as_deref(),
            Ok("0")
        );
        tracing::info!(enabled = on, "registered-buffer root-view loose fallback");
        on
    })
}

/// Ticks of [`let_go_idle`] and the last tick each loose window was used.
/// The tick doubles as the window's LRU key when the count ceiling is hit.
static IDLE_TICK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LOOSE_USED: Mutex<BTreeMap<(u64, u64), u64>> = Mutex::new(BTreeMap::new());
/// Ticks without a use before a window is idle when nothing is pressing
/// (`VICTORY_IDLE_FRAMES`, default 2). Under pressure all unused windows go
/// at once, whatever their age.
fn idle_frames() -> u64 {
    static FRAMES: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *FRAMES.get_or_init(|| {
        std::env::var("VICTORY_IDLE_FRAMES")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(2)
    })
}

/// Hard ceiling on live loose windows (`VICTORY_ROOT_VIEW_WINDOWS`). The
/// budget alone was not enough: thousands of distinct root-view addresses a
/// frame left more windows pinned by lists than could be reclaimed, until
/// `shared_buffer` started failing with 0x8007000E.
fn window_limit() -> usize {
    static LIMIT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *LIMIT.get_or_init(|| {
        const DEFAULT: usize = 256;
        const CEILING: usize = DEFAULT + 512;
        let raw = std::env::var("VICTORY_ROOT_VIEW_WINDOWS").ok();
        let n = match raw.as_deref().map(str::trim) {
            None | Some("") => DEFAULT,
            Some(v) if v.eq_ignore_ascii_case("unlimited") => {
                tracing::warn!(value = v, "VICTORY_ROOT_VIEW_WINDOWS=unlimited refused; using the default");
                DEFAULT
            }
            Some(v) => match v.parse::<usize>() {
                Ok(n) if n > 0 && n <= CEILING => n,
                _ => {
                    tracing::warn!(value = v, ceiling = CEILING, "VICTORY_ROOT_VIEW_WINDOWS out of range; using the default");
                    DEFAULT
                }
            },
        };
        tracing::info!(loose_window_limit = n, "root-view window ceiling");
        n
    })
}

/// Fraction of `VICTORY_CARD_BUFFERS_MB` at which [`let_go_idle`] begins to
/// release unused loose windows. Half, not three quarters: allocation
/// failures start well before the nominal cap on an 8 GB card.
fn reclaim_at() -> u64 {
    card_limits().1 / 2
}

/// Number of loose windows currently in the map (diagnostics and ceiling).
fn loose_len() -> usize {
    LOOSE.read().unwrap_or_else(|e| e.into_inner()).len()
}

/// Whether one more copy of `size` bytes may be made.
fn shadow_room(size: u64) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    let (least, most) = card_limits();
    if size < least {
        return true;
    }
    if SHADOW_BYTES.load(Relaxed).saturating_add(size) <= most {
        return true;
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        tracing::warn!(
            size_mb = size >> 20,
            live_mb = SHADOW_BYTES.load(Relaxed) >> 20,
            limit_mb = most >> 20,
            "no more host copies of title buffers: the shadow budget is spent (logged once)"
        );
    });
    false
}

/// Whether a cold copy of a registered buffer may be given back while its
/// title buffer stays registered (`VICTORY_BUFFER_COPY_RECLAIM`, on by
/// default; `=0` keeps the old behaviour: a registered copy lives until the
/// title unregisters the buffer). Adapted from itkomarov/dirtemu `4c1c518e3f`:
/// host copies pinned only by their registration were refused under pressure
/// while windows were evicted instead.
pub(crate) fn buffer_copy_reclaim() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        let on = !matches!(std::env::var("VICTORY_BUFFER_COPY_RECLAIM").as_deref(), Ok("0"));
        tracing::info!(enabled = on, "registered-buffer copy reclamation");
        on
    })
}

/// How long a registered buffer's copy may go untouched before the idle
/// sweep gives it back (`VICTORY_BUFFER_COPY_IDLE_MS`, default 10 s). Pressure
/// reclamation ignores this age.
fn buffer_copy_idle_ms() -> u64 {
    static IDLE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *IDLE.get_or_init(|| {
        std::env::var("VICTORY_BUFFER_COPY_IDLE_MS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(10_000)
    })
}

/// Bytes of cold registered-buffer copies given back: since the start, and
/// since the last frame log.
static BUFFER_RECLAIMED: [std::sync::atomic::AtomicU64; 2] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 2];

/// A copy no list, slot or pending write is using. This baseline has no
/// card-side twin, so only our own owners need checking: a descriptor slot
/// holds an `Arc<Shadow>` in its `kept` entry, and a view or a list its own.
fn unused_copy(shadow: &Arc<Shadow>) -> bool {
    Arc::strong_count(shadow) == 1
        && shadow.pending.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}

/// Gives back up to `needed` bytes of cold registered-buffer copies, oldest
/// use first. The `Entry` stays: the title buffer is still registered, and
/// the next [`find`] makes a fresh copy. `idle_ms == 0` takes every unused
/// copy (pressure); otherwise only ones untouched for that long. Returns
/// the bytes freed; dropping the last `Arc` updates [`SHADOW_BYTES`].
fn release_unused_buffers(map: &mut BTreeMap<(u64, usize), Entry>, needed: u64, idle_ms: u64) -> u64 {
    use std::sync::atomic::Ordering::Relaxed;
    let now = crate::host::now_ms();
    let mut candidates: Vec<(u64, (u64, usize))> = map
        .iter()
        .filter_map(|(key, entry)| {
            let shadow = entry.shadow.as_ref()?;
            let used = shadow.used.load(Relaxed);
            (unused_copy(shadow) && now.saturating_sub(used) >= idle_ms).then_some((used, *key))
        })
        .collect();
    candidates.sort_unstable();
    let mut freed = 0;
    for (_, key) in candidates {
        if freed >= needed {
            break;
        }
        if let Some(entry) = map.get_mut(&key)
            && entry.shadow.as_ref().is_some_and(unused_copy)
            && let Some(shadow) = entry.shadow.take()
        {
            freed += shadow.len;
            drop(shadow);
        }
    }
    if freed != 0 {
        changed();
        for count in &BUFFER_RECLAIMED {
            count.fetch_add(freed, Relaxed);
        }
    }
    freed
}

// SAFETY: D3D12 resources are free-threaded; `data` is a persistent mapping
// written only on the submitting thread.
unsafe impl Send for Shadow {}
// SAFETY: as above.
unsafe impl Sync for Shadow {}

impl Shadow {
    /// The host GPU address of a title address inside the buffer.
    pub(crate) fn gpu(&self, address: u64) -> u64 {
        self.gpu + (address - self.start)
    }

    /// Bytes from a title address to the buffer's end.
    pub(crate) fn left(&self, address: u64) -> u64 {
        (self.start + self.len).saturating_sub(address)
    }

    /// `n` dwords of the copy at title address `address` (tests).
    #[cfg(test)]
    pub(crate) fn read_host(&self, address: u64, n: usize) -> Vec<u32> {
        let at = (address - self.start) as usize;
        assert!(at + 4 * n <= self.len as usize);
        // SAFETY: inside the mapping (checked); the GPU is done with it.
        unsafe { std::slice::from_raw_parts(self.data.add(at).cast::<u32>(), n).to_vec() }
    }

    /// Writes `bytes` into the copy at title address `address`, as shaders
    /// do (tests).
    #[cfg(test)]
    pub(crate) fn write_host(&self, address: u64, bytes: &[u8]) {
        let at = (address - self.start) as usize;
        assert!(at + bytes.len() <= self.len as usize);
        // SAFETY: inside the mapping (checked).
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.data.add(at), bytes.len()) };
    }

    /// Up to 64 bytes of the copy at title address `address`, as floats, and
    /// which copy it is (diagnostics: what shaders see there).
    #[cfg(feature = "diagnostics")]
    pub(crate) fn peek(&self, address: u64, len: u64) -> String {
        let at = address.saturating_sub(self.start) as usize;
        let n = (len.min(64) as usize).min((self.len as usize).saturating_sub(at)) / 4;
        // SAFETY: inside the mapping (checked); a racing GPU write only makes
        // the logged value stale.
        let v = unsafe { std::slice::from_raw_parts(self.data.add(at).cast::<f32>(), n) };
        format!("copy {:#x}+{:#x} {v:?}", self.start, self.len)
    }

    /// Offset of a title address from the buffer's start.
    pub(crate) fn offset(&self, address: u64) -> u64 {
        address - self.start
    }

    /// Where the title memory it copies starts, and its length.
    pub(crate) fn range(&self) -> (u64, u64) {
        (self.start, self.len)
    }

    /// After a submission whose shaders wrote title memory at addresses they
    /// computed (`crate::memory`), somewhere in the 64 KiB page at `page`:
    /// the bytes of the page (cut to the copy) that differ from title memory
    /// go back into it, when the title has not written the page since the
    /// copy took it (then title memory is the copy as it was before the
    /// submission, and what differs is what the GPU wrote). Returns the
    /// bytes written; a page the title wrote meanwhile keeps the title's
    /// bytes (logged once).
    // shortcut: a page the copy holds only in part (at its ends) has no
    // "copied" mark and is compared without the title-write check.
    pub(crate) fn copy_back_page(&self, page: usize) -> usize {
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (from, to) = (page.max(start), (page + PAGE).min(end));
        if from >= to || crate::watch::skip_gpu_copy_back(from, to) {
            return 0;
        }
        if let Some(t) = &self.tracked
            && t.changed(page / PAGE)
        {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| {
                tracing::warn!(
                    page = format_args!("{page:#x}"),
                    "the title and translated shaders both wrote a page of title memory in one submission: the title's bytes kept (logged once)"
                )
            });
            return 0;
        }
        let n = to - from;
        // SAFETY: inside the mapping; only the submitting thread writes it.
        let host = unsafe { std::slice::from_raw_parts(self.data.add(from - start), n) };
        let mut title = vec![0u8; n];
        if !crate::host::read_into(from as *const u8, &mut title) || title == host {
            return 0;
        }
        {
            let _writing = crate::watch::writing(from, n);
            crate::host::write_mapped(from as *mut u8, host.as_ptr(), n);
        }
        // Our write is not the title's: the copy holds the page as it is.
        if let Some(t) = &self.tracked {
            t.taken(&[page / PAGE]);
        }
        n
    }

    /// Brings `len` bytes at `address` up to date when `list` is submitted,
    /// and keeps the copy alive until the list is reset.
    pub(crate) fn refresh(self: &Arc<Self>, list: &HostList, address: u64, len: u64) {
        let len = len.min(self.start + self.len - address);
        list.defer_refresh(self, address as usize, len as usize);
    }

    fn new(buffer: ID3D12Resource, data: *mut u8, gpu: u64, start: u64, len: u64) -> Arc<Shadow> {
        SHADOW_BYTES.fetch_add(len, std::sync::atomic::Ordering::Relaxed);
        let tracked = crate::watch::track(start as usize, len as usize, true);
        let marks = tracked.as_ref().and_then(|_| marks().take(pages(start, len)));
        let shadow = Arc::new(Shadow {
            buffer,
            data,
            gpu,
            start,
            len,
            tracked,
            pending: Mutex::default(),
            before: Mutex::default(),
            marks,
            used: std::sync::atomic::AtomicU64::new(crate::host::now_ms()),
        });
        if let Some(base) = marks {
            self::marks().owners.insert(base, Arc::downgrade(&shadow));
        }
        shadow
    }

    /// The view-mark entry (`victory_shader::emit`, "Write marks") of a
    /// view of this copy whose first byte is at title address `start`: the
    /// bit of that byte's page and its offset in the page. None where
    /// writes through it are not marked (memory not tracked, or no bits
    /// left): such views declare what they write ([`Shadow::gpu_writes`]).
    pub(crate) fn mark_entry(&self, start: u64) -> Option<(u32, u32)> {
        let base = self.marks?;
        let page = (start >> 16).checked_sub(self.start >> 16)?;
        Some((base + u32::try_from(page).ok()?, (start & 0xFFFF) as u32))
    }

    /// Whether writes through views of this copy are marked.
    pub(crate) fn marked(&self) -> bool {
        self.marks.is_some()
    }

    /// `[address, address + len)` cut to the buffer, as offsets in the copy.
    fn inside(&self, address: usize, len: usize) -> (usize, usize) {
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let from = address.clamp(start, end);
        (from - start, (address + len).clamp(from, end) - start)
    }

    /// Shaders of `list` may write `[address, address + len)` of the copy
    /// (unordered access): after the list's submission has run, the range
    /// is copied back into title memory, where the title reads it; until
    /// then no refresh copies title memory over it. Call after the
    /// [`Shadow::refresh`] that gives the shaders the title's data.
    ///
    /// shortcut: what shaders wrote is found by keeping the range's bytes
    /// before the submission (a copy per declared range and submission);
    /// a GPU-side dirty mask would save that if big ranges make it slow.
    ///
    /// `marked`: the shaders mark the pages they write through this copy's
    /// views (`victory_shader::emit`, "Write marks"): no snapshot then, only
    /// the pages they marked are compared ([`Shadow::copy_back_marked`]).
    pub(crate) fn gpu_writes(self: &Arc<Self>, list: &HostList, address: u64, len: u64, marked: bool) {
        let len = len.min(self.left(address));
        list.defer_gpu_write(self, address as usize, len as usize, marked && self.marked());
    }

    /// At submission, after the range's refresh: a submitted list's shaders
    /// write this range. Its bytes are kept to tell later what the GPU wrote:
    /// per copy and submission, segments covering the ranges the submission
    /// declares (the world declares overlapping views of its 174 MB heap
    /// dozens of times; one segment over all of them copied most of the
    /// heap), in reused memory (fresh snapshots cost ~2.3 million page
    /// faults per world frame).
    ///
    /// With `marked`, nothing is kept: the pages are armed instead, so that
    /// a title write there before the copy-back keeps the page's bytes from
    /// before it ([`crate::watch::Tracked::arm`]).
    pub(crate) fn writing(&self, address: usize, len: usize, marked: bool) {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((address, address + len));
        if marked && let Some(t) = &self.tracked {
            t.arm(address, address + len);
            return;
        }
        let (from, to) = self.inside(address, len);
        if from >= to {
            return;
        }
        // SAFETY: inside the mapping.
        let host = |a: usize, b: usize| unsafe { std::slice::from_raw_parts(self.data.add(a), b - a) };
        let mut before = self.before.lock().unwrap_or_else(|e| e.into_inner());
        let segments = &mut before.0;
        // The segments the range overlaps or touches.
        let first = segments.partition_point(|(at, bytes)| at + bytes.len() < from);
        let last = first + segments[first..].iter().take_while(|(at, _)| *at <= to).count();
        if let [(at, bytes)] = &segments[first..last]
            && *at <= from
            && to <= at + bytes.len()
        {
            return;
        }
        let start = segments.get(first).filter(|_| first < last).map_or(from, |s| s.0.min(from));
        let end = segments[first..last].last().map_or(to, |(at, bytes)| (at + bytes.len()).max(to));
        #[cfg(feature = "diagnostics")]
        let _timed = crate::watch::Timed(std::time::Instant::now(), crate::copystat::C::SnapshotUs);
        #[cfg(feature = "diagnostics")]
        crate::copystat::add(crate::copystat::C::SnapshotBytes, (end - start) as u64);
        #[cfg(feature = "diagnostics")]
        crate::copystat::snapshot(self.start, self.len, (end - start) as u64);
        // Parts newly covered from the copy, the rest as it was taken.
        let mut grown = pooled(end - start);
        let mut at = start;
        for (taken, bytes) in segments.drain(first..last) {
            grown.extend_from_slice(host(at, taken));
            grown.extend_from_slice(&bytes);
            at = taken + bytes.len();
            give_back(bytes);
        }
        grown.extend_from_slice(host(at, end));
        segments.insert(first, (start, grown));
    }

    /// After the submission ran: copies the bytes its shaders wrote back
    /// into title memory (unmapped pages left alone), and only those: the
    /// title's threads write the same buffers while the GPU runs (its
    /// command memory shares the big GPU heap with what shaders write), and
    /// putting back the copy's older bytes there broke the title's own
    /// records (a fence list read as -1, title+0x4e9b54a). Returns the bytes
    /// written.
    pub(crate) fn copy_back(&self, address: usize, len: usize) -> usize {
        self.copy_back_or_not(address, len, true)
    }

    /// After the submission ran: what its shaders wrote in the range stays
    /// in the copy and does not go into title memory (they computed it
    /// from memory with no copy, `crate::memory`).
    pub(crate) fn keep_writes(&self, address: usize, len: usize) {
        self.copy_back_or_not(address, len, false);
    }

    fn copy_back_or_not(&self, address: usize, len: usize, back: bool) -> usize {
        let mut snapshot = self.before.lock().unwrap_or_else(|e| e.into_inner());
        let (segments, compared) = &mut *snapshot;
        let mut written = 0;
        let (from, to) = self.inside(address, len);
        let start = self.start as usize;
        if let Some((taken, before)) = segments.iter().find(|(at, bytes)| *at <= from && to <= at + bytes.len())
            && back
            && from < to
            && !crate::watch::skip_gpu_copy_back(from, to)
        {
            let before = &before[from - taken..to - taken];
            #[cfg(feature = "diagnostics")]
            let _timed = crate::watch::Timed(std::time::Instant::now(), crate::copystat::C::CompareUs);
            // By 64 KiB piece: the copy compared with its bytes before the
            // submission, title memory read only where the GPU wrote.
            const PIECE: usize = 64 << 10;
            let mut title = vec![0u8; PIECE];
            let mut synced = Vec::new();
            let mut at = from;
            while at < to {
                let n = (PIECE - (start + at) % PIECE).min(to - at);
                // SAFETY: inside the mapping; only the submitting thread
                // writes it.
                let host = unsafe { std::slice::from_raw_parts_mut(self.data.add(at), n) };
                let old = &before[at - from..at - from + n];
                let title = &mut title[..n];
                // A whole piece is compared once per submission, whichever
                // declared ranges overlap it: then what the GPU wrote there
                // went back.
                if n == PIECE && !compared.insert(start + at) {
                    at += n;
                    continue;
                }
                #[cfg(feature = "diagnostics")]
                crate::copystat::add(crate::copystat::C::CompareBytes, n as u64);
                if host != old && crate::host::read_into((start + at) as *const u8, title) {
                    // Title memory with the GPU's bytes put in; the copy
                    // takes the title's bytes in turn.
                    let mut changed = false;
                    for ((t, h), o) in title.iter_mut().zip(host.iter_mut()).zip(old) {
                        if *h != *o && *t != *h {
                            *t = *h;
                            changed = true;
                        }
                        *h = *t;
                    }
                    if changed {
                        let _writing = crate::watch::writing(start + at, n);
                        crate::host::write_mapped((start + at) as *mut u8, title.as_ptr(), n);
                        written += n;
                    }
                    synced.push((start + at) / PAGE);
                }
                at += n;
            }
            // Pages made equal to title memory are current in the copy, so
            // our own write is not taken for the title's; others keep what
            // they had (a title write there shows at the next refresh).
            let (first, last) = ((start + from).div_ceil(PAGE), (start + to) / PAGE);
            if let Some(t) = &self.tracked {
                let whole: Vec<usize> = synced.into_iter().filter(|p| (first..last).contains(p)).collect();
                t.taken(&whole);
            }
        }
        // Every submitted step that declared the range is done with it (one
        // submission runs at a time), and the snapshot with the last range.
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        pending.remove(&(address, address + len));
        if pending.is_empty() {
            compared.clear();
            for (_, bytes) in segments.drain(..) {
                give_back(bytes);
            }
            if let Some(t) = &self.tracked {
                t.disarm();
            }
        }
        written
    }

    /// After a submission whose shaders marked the 64 KiB title page at
    /// `page` as written through views of this copy: the bytes they changed
    /// go into title memory, and the copy takes the title's others. What
    /// they changed is what differs from the copy's bytes before the
    /// submission: title memory where the title has not written the page
    /// since the copy took it, else what the page held when the title first
    /// wrote it ([`crate::watch::Tracked::saved`], if the page was armed).
    /// Returns the bytes written.
    // shortcut: a page the title wrote that was not armed (a write through
    // the heap's views no list declared) keeps the title's bytes, losing
    // the shaders' there (counted).
    pub(crate) fn copy_back_marked(&self, page: usize) -> usize {
        let Some(t) = &self.tracked else {
            return 0;
        };
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (from, to) = (page.max(start), (page + PAGE).min(end));
        if from >= to || crate::watch::skip_gpu_copy_back(from, to) {
            return 0;
        }
        // Our own write below must not save the page for this copy again.
        t.unarm(page / PAGE);
        let saved = t.saved(page / PAGE);
        if saved.is_none() && t.changed(page / PAGE) {
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::MarkedKept, 1);
            return 0;
        }
        let n = to - from;
        // SAFETY: inside the mapping; only the submitting thread writes it.
        let host = unsafe { std::slice::from_raw_parts_mut(self.data.add(from - start), n) };
        let mut title = vec![0u8; n];
        if !crate::host::read_into(from as *const u8, &mut title) {
            return 0;
        }
        let written = match &saved {
            // The title's bytes are the copy's from before: what differs is
            // the shaders'.
            None => (*host != title[..]).then_some(host.as_ptr()),
            Some(before) => {
                let before = &before[from - page..to - page];
                let mut changed = false;
                for ((t, h), b) in title.iter_mut().zip(host.iter_mut()).zip(before) {
                    if *h != *b && *t != *h {
                        *t = *h;
                        changed = true;
                    }
                    *h = *t;
                }
                changed.then_some(title.as_ptr())
            }
        };
        if let Some(bytes) = written {
            let _writing = crate::watch::writing(from, n);
            crate::host::write_mapped(from as *mut u8, bytes, n);
        }
        // Equal to title memory now: taken, unless it holds the page in part.
        if from == page && to == page + PAGE {
            t.taken(&[page / PAGE]);
        }
        written.map_or(0, |_| n)
    }

    /// At submission: copies what changed of `[address, address + len)`
    /// since it was last copied (all of it if the memory is not
    /// write-watched). Returns the bytes copied.
    pub(crate) fn update(&self, address: usize, len: usize) -> usize {
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (from, to) = (address.max(start), (address + len).min(end));
        if from >= to {
            return 0;
        }
        let mut busy: Vec<(usize, usize)> = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .copied()
            .filter(|&(a, e)| a < to && e > from)
            .collect();
        if !busy.is_empty() {
            // Around ranges shaders are writing: the gaps, each as below
            // (in the world most submissions have such ranges; copying the
            // gaps whole cost ~1 s per frame). Under them, what the title
            // wrote since it was taken (`update_busy`).
            busy.sort_unstable();
            let (mut at, mut bytes) = (from, 0);
            for (a, e) in busy {
                let (a, e) = (a.max(from), e.min(to));
                if a > at {
                    bytes += self.update_free(at, a);
                }
                if e > a.max(at) {
                    bytes += self.update_busy(a.max(at), e);
                }
                at = at.max(e);
            }
            if at < to {
                bytes += self.update_free(at, to);
            }
            return bytes;
        }
        self.update_free(from, to)
    }

    /// [`Shadow::update`] of `[from, to)` where a list submitted earlier
    /// declared that shaders write. A submission waits for the one before it,
    /// so none of this submission's shaders has run yet: the pages the title
    /// wrote since they were taken are copied as anywhere else. Skipped, the
    /// title's constants there stayed stale for the whole submission (a
    /// dispatch read its sizes as zeros and looped until the device was
    /// removed). The same bytes go into the snapshot `writing` took, so
    /// copy-back neither takes them for the GPU's nor puts them back over a
    /// later title write.
    fn update_busy(&self, from: usize, to: usize) -> usize {
        let Some(t) = &self.tracked else {
            return 0;
        };
        let runs = t.take(from, to);
        if runs.is_empty() {
            return 0;
        }
        let start = self.start as usize;
        let mut before = self.before.lock().unwrap_or_else(|e| e.into_inner());
        let mut copied = 0;
        for (a, b) in runs {
            copied += self.copy(a, b);
            let (a, b) = (a - start, b - start);
            for (at, bytes) in before.0.iter_mut() {
                let (s, e) = ((*at).max(a), (*at + bytes.len()).min(b));
                if s < e {
                    // SAFETY: inside the mapping.
                    let host = unsafe { std::slice::from_raw_parts(self.data.add(s), e - s) };
                    bytes[s - *at..e - *at].copy_from_slice(host);
                }
            }
        }
        copied
    }

    /// [`Shadow::update`] of `[from, to)` (inside the buffer) where no
    /// shader writes: the pages changed since taken, or all of it where the
    /// memory is not tracked.
    fn update_free(&self, from: usize, to: usize) -> usize {
        if let Some(t) = &self.tracked {
            #[cfg(feature = "diagnostics")]
            let started = std::time::Instant::now();
            let runs = t.take(from, to);
            #[cfg(feature = "diagnostics")]
            crate::copystat::add(crate::copystat::C::WatchUs, started.elapsed().as_micros() as u64);
            // Cut to the range: next to it shaders may be writing the copy.
            let copied: usize = runs.into_iter().map(|(a, b)| self.copy(a, b)).sum();
            #[cfg(feature = "diagnostics")]
            {
                use crate::copystat::{C, add};
                add(C::Watches, 1);
                add(C::Checked, (to - from) as u64);
                add(C::Unchanged, (to - from).saturating_sub(copied) as u64);
            }
            return copied;
        }
        #[cfg(feature = "diagnostics")]
        let started = std::time::Instant::now();
        self.copy(from, to);
        #[cfg(feature = "diagnostics")]
        {
            use crate::copystat::{C, add};
            add(C::WholeBytes, (to - from) as u64);
            add(C::WholeUs, started.elapsed().as_micros() as u64);
        }
        to - from
    }

    /// Copies title memory `[from, to)`, cut to the buffer, into the copy.
    fn copy(&self, from: usize, to: usize) -> usize {
        let (start, end) = (self.start as usize, (self.start + self.len) as usize);
        let (from, to) = (from.max(start), to.min(end));
        // SAFETY: inside the mapping (`from` and `to` are within the buffer).
        let at = unsafe { self.data.add(from - start) };
        crate::host::copy_mapped(at, from as *const u8, to - from, false);
        to - from
    }
}

impl Drop for Shadow {
    fn drop(&mut self) {
        SHADOW_BYTES.fetch_sub(self.len, std::sync::atomic::Ordering::Relaxed);
        if let Some(base) = self.marks {
            let mut m = marks();
            m.owners.remove(&base);
            m.give_back(base, pages(self.start, self.len));
        }
    }
}

/// The 64 KiB title pages `[start, start + len)` touches.
fn pages(start: u64, len: u64) -> u32 {
    ((start + len.max(1) - 1) >> 16).saturating_sub(start >> 16) as u32 + 1
}

/// The bits of the buffer views' written-pages bitmap (`victory_shader::
/// emit`, "Write marks"): a run per tracked copy, a bit per title page it
/// touches, for as long as it lives.
#[derive(Default)]
struct Marks {
    /// Free runs below `end`, by first bit: their length.
    free: BTreeMap<u32, u32>,
    /// Bits handed out at some time: those past it are clear.
    end: u32,
    /// The copy holding each run, by its first bit.
    owners: BTreeMap<u32, std::sync::Weak<Shadow>>,
}

static MARKS: Mutex<Marks> = Mutex::new(Marks {
    free: BTreeMap::new(),
    end: 0,
    owners: BTreeMap::new(),
});

fn marks() -> std::sync::MutexGuard<'static, Marks> {
    MARKS.lock().unwrap_or_else(|e| e.into_inner())
}

impl Marks {
    /// A run of `n` bits: its first. None when the bitmap is full (the last
    /// bit takes the marks of offsets past it, so it is never handed out).
    fn take(&mut self, n: u32) -> Option<u32> {
        if let Some((&at, &len)) = self.free.iter().find(|&(_, &len)| len >= n) {
            self.free.remove(&at);
            if len > n {
                self.free.insert(at + n, len - n);
            }
            return Some(at);
        }
        if self.end + n < victory_shader::emit::VIEW_WRITE_BITS {
            self.end += n;
            return Some(self.end - n);
        }
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::warn!("no bits left in the views' written-pages bitmap: copies made now declare their shaders' writes"));
        None
    }

    /// The run of `n` bits at `at` is free again (joined to its neighbours).
    fn give_back(&mut self, mut at: u32, mut n: u32) {
        if let Some((&before, &len)) = self.free.range(..at).next_back()
            && before + len == at
        {
            self.free.remove(&before);
            (at, n) = (before, n + len);
        }
        if let Some(len) = self.free.remove(&(at + n)) {
            n += len;
        }
        self.free.insert(at, n);
    }
}

/// The buffer views' written-pages bitmap: the buffer, its mapping (bits
/// as dwords) and host GPU address.
struct Bitmap {
    _buffer: ID3D12Resource,
    data: usize,
    gpu: u64,
}

// SAFETY: D3D12 resources are free-threaded; the mapping is read and cleared
// only between submissions, which run one at a time.
unsafe impl Send for Bitmap {}
// SAFETY: as above.
unsafe impl Sync for Bitmap {}

fn bitmap() -> Option<&'static Bitmap> {
    static BITMAP: std::sync::OnceLock<Option<Bitmap>> = std::sync::OnceLock::new();
    BITMAP
        .get_or_init(|| {
            let bytes = u64::from(victory_shader::emit::VIEW_WRITE_BITS / 8);
            let (buffer, data) = host()?.shared_buffer(bytes)?;
            crate::host::name(&buffer, || "views' written pages".into());
            // SAFETY: our mapped buffer of `bytes` bytes.
            unsafe { std::ptr::write_bytes(data, 0, bytes as usize) };
            // SAFETY: a live buffer.
            let gpu = unsafe { buffer.GetGPUVirtualAddress() };
            Some(Bitmap {
                _buffer: buffer,
                data: data as usize,
                gpu,
            })
        })
        .as_ref()
}

/// The host GPU address of the buffer views' written-pages bitmap, for the
/// root UAV of shaders that mark their writes.
pub(crate) fn view_writes() -> Option<u64> {
    bitmap().map(|b| b.gpu)
}

/// After a submission: every page its shaders marked as written through
/// views goes back ([`Shadow::copy_back_marked`]), but for pages in
/// `withheld` (ranges of copies that lists whose writes stay out of title
/// memory declared); the bitmap is cleared. Before the copy-backs of
/// declared ranges, which disarm the copies.
// shortcut: marks do not tell lists apart: a page that a withheld list and
// another both wrote through views goes back unless the withheld list
// declared it.
pub(crate) fn copy_back_marks(withheld: &[(Arc<Shadow>, usize, usize)]) {
    let Some(b) = bitmap() else {
        return;
    };
    #[cfg(feature = "diagnostics")]
    let _timed = crate::watch::Timed(std::time::Instant::now(), crate::copystat::C::MarkedUs);
    let words = (victory_shader::emit::VIEW_WRITE_BITS / 32) as usize;
    // SAFETY: the mapped bitmap; the GPU is done with it (one submission
    // runs at a time).
    let bits = unsafe { std::slice::from_raw_parts_mut(b.data as *mut u32, words) };
    // Marks of offsets past the bitmap land in its last bit, no copy's.
    bits[words - 1] = 0;
    let mut marked = Vec::new();
    let used = (marks().end as usize).div_ceil(32).min(words);
    for (w, word) in bits[..used].iter_mut().enumerate() {
        let mut x = std::mem::take(word);
        while x != 0 {
            marked.push((w * 32) as u32 + x.trailing_zeros());
            x &= x - 1;
        }
    }
    if marked.is_empty() {
        return;
    }
    let pages: Vec<(Arc<Shadow>, usize)> = {
        let m = marks();
        marked
            .iter()
            .filter_map(|&n| {
                let (&base, copy) = m.owners.range(..=n).next_back()?;
                let copy = copy.upgrade()?;
                let k = n - base;
                (k < pages(copy.start, copy.len)).then(|| {
                    let page = (((copy.start >> 16) + u64::from(k)) << 16) as usize;
                    (copy, page)
                })
            })
            .collect()
    };
    for (copy, page) in pages {
        if withheld
            .iter()
            .any(|(c, a, n)| Arc::ptr_eq(c, &copy) && *a < page + PAGE && page < a + n)
        {
            continue;
        }
        let written = copy.copy_back_marked(page);
        #[cfg(feature = "diagnostics")]
        {
            crate::copystat::add(crate::copystat::C::MarkedPages, 1);
            crate::copystat::add(crate::copystat::C::MarkedBytes, written as u64);
        }
        #[cfg(not(feature = "diagnostics"))]
        let _ = written;
    }
}

struct Entry {
    end: u64,
    shadow: Option<Arc<Shadow>>,
}

/// Title buffers by (start address, resource), with their copy once made.
static BUFFERS: Mutex<BTreeMap<(u64, usize), Entry>> = Mutex::new(BTreeMap::new());

fn buffers() -> std::sync::MutexGuard<'static, BTreeMap<(u64, usize), Entry>> {
    BUFFERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Counts copies made and title buffers released: [`all`] may differ when
/// it changed.
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The generation of [`all`]: read it before calling that.
pub(crate) fn generation() -> u64 {
    GENERATION.load(std::sync::atomic::Ordering::Acquire)
}

fn changed() {
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Release);
}

/// A title buffer exists at `start` (`len` bytes).
pub(crate) fn register(resource: usize, start: u64, len: u64) {
    buffers().insert(
        (start, resource),
        Entry {
            end: start + len,
            shadow: None,
        },
    );
}

/// The title released it; lists that still hold its copy keep it alive.
pub(crate) fn unregister(resource: usize, start: u64) {
    if buffers().remove(&(start, resource)).is_some_and(|e| e.shadow.is_some()) {
        changed();
    }
}

/// Whether one of the 64 registered buffers nearest below `address` holds
/// it. The title's heap has thousands of allocations; a buffer further down
/// is deliberately treated as loose memory ([`loose`]).
fn in_buffer(map: &BTreeMap<(u64, usize), Entry>, address: u64) -> bool {
    map.range(..=(address, usize::MAX))
        .rev()
        .take(64)
        .any(|(_, e)| e.end > address)
}

/// The copy of the innermost title buffer holding `[address, address +
/// len)`, made on first use.
pub(crate) fn find(address: u64, len: u64) -> Option<Arc<Shadow>> {
    find_inner(address, len, true)
}

/// [`find`], with `count` off for the speculative attempts a root view makes
/// after freeing idle windows: a refusal on the first attempt is not a
/// refusal of the draw.
fn find_inner(address: u64, len: u64, count: bool) -> Option<Arc<Shadow>> {
    let end = address.checked_add(len.max(1))?;
    let mut map = buffers();
    let key = map
        .range(..=(address, usize::MAX))
        .rev()
        .take(64)
        .find(|(_, e)| e.end >= end)
        .map(|(k, _)| *k);
    let Some(key) = key else {
        drop(map);
        return loose(address, end);
    };
    // The title keeps its buffer registered even when we give its cold copy
    // back: before refusing this one for the budget, reclaim copies no view,
    // list or pending write is using (and touch the one we found).
    let size = {
        let entry = map.get(&key)?;
        if let Some(shadow) = &entry.shadow {
            shadow.used.store(crate::host::now_ms(), std::sync::atomic::Ordering::Relaxed);
            return entry.shadow.clone();
        }
        (entry.end - key.0).next_multiple_of(1 << 16)
    };
    if buffer_copy_reclaim() && !shadow_room(size) && size <= card_limits().1 {
        let needed = SHADOW_BYTES.load(std::sync::atomic::Ordering::Relaxed)
            .saturating_add(size)
            .saturating_sub(card_limits().1);
        release_unused_buffers(&mut map, needed, 0);
    }
    let entry = map.get_mut(&key)?;
    if entry.shadow.is_none() {
        let len = entry.end - key.0;
        // Rounded up so that views ending in the buffer's last 256 bytes fit.
        // Shaders write some buffers (unordered access), so not upload memory.
        if !shadow_room(len.next_multiple_of(1 << 16)) {
            if count {
                FIND_BUFFER_BUDGET.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
            return None;
        }
        let (buffer, data) = host()?.shared_buffer(len.next_multiple_of(1 << 16))?;
        crate::host::name(&buffer, || format!("title buffer {:#x}+{len:#x}", key.0));
        // SAFETY: a live buffer.
        let gpu = unsafe { buffer.GetGPUVirtualAddress() };
        if len >= 16 << 20 {
            tracing::info!(
                start = format_args!("{:#x}", key.0),
                len,
                "large buffer copied to the host"
            );
        } else {
            tracing::debug!(
                start = format_args!("{:#x}", key.0),
                len,
                "buffer copied to the host"
            );
        }
        entry.shadow = Some(Shadow::new(buffer, data, gpu, key.0, len));
        changed();
    }
    let shadow = entry.shadow.as_ref()?;
    shadow.used.store(crate::host::now_ms(), std::sync::atomic::Ordering::Relaxed);
    Some(shadow.clone())
}

/// The copy holding `address` for a view without a size (a root view, which
/// the host does not bound): in memory outside buffers, one with at least
/// `reach` bytes after `address`. A window ending sooner than the data read
/// through the view is a GPU page fault.
pub(crate) fn find_reaching(address: u64, reach: u64) -> Option<Arc<Shadow>> {
    note_cause(NullCause::Other);
    if in_buffer(&buffers(), address) {
        // The buffer is registered but its copy may have been refused by the
        // budget. Before giving the draw a 1 MiB fallback sink (another
        // allocation, and one per distinct root address), release unused
        // loose windows and try the real copy again.
        if let Some(shadow) = find_inner(address, 1, false) {
            return Some(shadow);
        }
        if evict_unused(0, None) > 0 && let Some(shadow) = find_inner(address, 1, false) {
            return Some(shadow);
        }
        note_cause(NullCause::Budget);
        FIND_BUFFER_BUDGET.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if registered_loose() {
            // The registered copy is genuinely refused. A sink would be one
            // 1 MiB allocation per distinct root address; the loose cache is
            // shared per 1 MiB cell and bounded by `VICTORY_ROOT_VIEW_WINDOWS`
            // and `VICTORY_CARD_BUFFERS_MB`. `loose` reclaims unused windows
            // before allocating, so this cannot grow the working set without
            // bound. If even that fails the caller keeps its null fallback.
            FIND_BUFFER_LOOSE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return loose(address, address.checked_add(reach)?);
        }
        return None;
    }
    note_cause(NullCause::Other);
    FIND_OUTSIDE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    loose(address, address.checked_add(reach)?)
}

/// Titles also use memory outside any buffer object as GPU memory (Grand
/// Theft Auto VI's interface vertices, from its own allocator). Such memory
/// gets copies of the aligned windows it touches.
///
/// A 4 MiB alignment made a view whose `address + reach` crossed the cell's
/// end take 8 MiB; at ~570 distinct outside root addresses a frame those
/// windows accumulated faster than they could be reclaimed. Windows are
/// still shared per aligned cell (never made per exact address), but the
/// cell is now 1 MiB and each window covers at least one cell: 1-2 MiB,
/// with room for a constant view's stream data past its 64 KiB reach.
const WINDOW: u64 = 1 << 20;

/// Copies of title memory outside buffers, by (start, length). Nearly every
/// walk only reads it; writers are the creation and eviction paths below.
static LOOSE: RwLock<BTreeMap<(u64, u64), Arc<Shadow>>> = RwLock::new(BTreeMap::new());

/// Per-key constructor tickets. A thread that missed a cache entry holds its
/// key's ticket while making the backing buffer, so concurrent misses on the
/// same key reuse one copy instead of allocating duplicates. Unrelated keys
/// allocate in parallel and no cache lock is held across D3D12 creation.
type PendingTickets = Mutex<BTreeMap<(u64, u64), std::sync::Weak<Mutex<()>>>>;

static LOOSE_BUILDING: PendingTickets = Mutex::new(BTreeMap::new());

/// The ticket for `key`, shared by every thread building that key now. The
/// map keeps weak references so a finished ticket disappears without a sweep.
fn pending_ticket(table: &PendingTickets, key: (u64, u64)) -> Arc<Mutex<()>> {
    let mut map = table.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = map.get(&key).and_then(std::sync::Weak::upgrade) {
        return existing;
    }
    if map.len() >= 64 {
        map.retain(|_, weak| weak.strong_count() > 0);
    }
    let ticket = Arc::new(Mutex::new(()));
    map.insert(key, Arc::downgrade(&ticket));
    ticket
}

/// The aligned window covering `[address, end)`: one cell at minimum, plus
/// whatever it takes to reach `end` when the view starts near a cell's end.
fn window_for(address: u64, end: u64) -> Option<(u64, u64)> {
    let start = address & !(WINDOW - 1);
    // Covering `end` (the root address plus its declared reach) leaves room
    // for whatever the shader reaches from it. The minimum of one cell
    // keeps a 64 KiB constant view from getting a window that faults as
    // soon as its vertex stream sits past the constants.
    let len = (end.checked_next_multiple_of(WINDOW)? - start).max(WINDOW);
    Some((start, len))
}

/// Opt-in: reuse any loose window covering the same cell when the exact
/// `(start, len)` key misses. The title asks for both a 1 MiB reach and a
/// 64 KiB reach at the same address, which otherwise builds two overlapping
/// windows for one cell and wastes half the 256-slot ceiling.
fn cell_cover() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_ROOT_VIEW_CELL_COVER"))
}

/// The smallest window already covering `[start, start + len)`, by its real
/// key, if cell-cover reuse is enabled.
fn covering_window(start: u64, len: u64) -> Option<((u64, u64), Arc<Shadow>)> {
    if !cell_cover() {
        return None;
    }
    let map = LOOSE.read().unwrap_or_else(|e| e.into_inner());
    map.range((start, 0)..=(start, u64::MAX))
        .find(|(k, _)| k.1 >= len)
        .map(|(k, s)| (*k, s.clone()))
}

fn loose(address: u64, end: u64) -> Option<Arc<Shadow>> {
    let (start, len) = window_for(address, end)?;
    let key = (start, len);
    let touch = || {
        LOOSE_USED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key, IDLE_TICK.load(std::sync::atomic::Ordering::Relaxed));
    };
    {
        // The window is there already (nearly always): readers share the lock.
        let map = LOOSE.read().unwrap_or_else(|e| e.into_inner());
        if let Some(shadow) = map.get(&key).cloned() {
            // Release the window map before the use map: `evict_unused`
            // takes them in the same order, but never while holding the
            // other.
            drop(map);
            touch();
            return Some(shadow);
        }
        drop(map);
        if let Some((cover_key, shadow)) = covering_window(start, len) {
            LOOSE_USED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(cover_key, IDLE_TICK.load(std::sync::atomic::Ordering::Relaxed));
            return Some(shadow);
        }
    }
    // Both ceilings are enforced before a new allocation. The oldest
    // unused windows go first; give up if every remaining one is in use.
    let at_limit = || loose_len() >= window_limit();
    let room = shadow_room(len);
    let limit = room && at_limit();
    if !room || limit {
        evict_unused(0, Some(window_limit().saturating_sub(1)));
        let room = shadow_room(len);
        let limit = room && at_limit();
        if !room || limit {
            // Both guards are checked here, so the code knows which one
            // still refuses after eviction; do not infer it from a counter.
            note_cause(if room { NullCause::WindowRefused } else { NullCause::Budget });
            FIND_LOOSE_BUDGET.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return None;
        }
    }
    // Serialize only the creators of this key: D3D12 creation, residency
    // confirmation and mapping run with no cache lock held, while unrelated
    // keys and all read walks proceed in parallel.
    let ticket = pending_ticket(&LOOSE_BUILDING, key);
    let _only = ticket.lock().unwrap_or_else(|e| e.into_inner());
    {
        let map = LOOSE.read().unwrap_or_else(|e| e.into_inner());
        if let Some(shadow) = map.get(&key).cloned() {
            drop(map);
            drop(_only);
            touch();
            return Some(shadow);
        }
        drop(map);
        if let Some((cover_key, shadow)) = covering_window(start, len) {
            drop(_only);
            LOOSE_USED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(cover_key, IDLE_TICK.load(std::sync::atomic::Ordering::Relaxed));
            return Some(shadow);
        }
    }
    let (buffer, data) = match host()?.shared_buffer(len) {
        Some(allocated) => allocated,
        None => {
            // D3D12 can refuse with 0x8007000E while `SHADOW_BYTES` is still
            // below the cap (VRAM / system-memory pressure, not our
            // counter). Release every unused window and retry before the
            // draw falls back to a filled or null sink view.
            evict_unused(0, None);
            match host()?.shared_buffer(len) {
                Some(allocated) => allocated,
                None => {
                    // The host refused to map a window twice, even after
                    // every unused one was released: an unmapped allocation,
                    // not a guess from the shadow byte counter.
                    note_cause(NullCause::Unmapped);
                    FIND_LOOSE_BUDGET.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    return None;
                }
            }
        }
    };
    crate::host::name(&buffer, || format!("title memory {start:#x}+{len:#x}"));
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() };
    tracing::debug!(
        start = format_args!("{start:#x}"),
        len,
        "loose memory copied to the host"
    );
    let shadow = Shadow::new(buffer, data, gpu, start, len);
    let mut map = LOOSE.write().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = map.get(&key).cloned() {
        // Another thread published the window while we allocated; keep theirs
        // and let ours go (Shadow::drop accounts for it). Drop outside the map
        // so the use-map lock is never taken while LOOSE is held.
        drop(map);
        drop(shadow);
        drop(_only);
        touch();
        return Some(existing);
    }
    map.insert(key, shadow.clone());
    drop(map);
    drop(_only);
    touch();
    changed();
    Some(shadow)
}

/// Releases loose windows that no list, slot or pending write is using.
/// `age == 0` takes all of them (pressure: budget refusal, allocation
/// failure, count ceiling); otherwise only those unused for `age` ticks.
/// With `limit`, the oldest-used idle windows go first until at most
/// `limit` remain. Returns the bytes freed; `Shadow::drop` updates
/// [`SHADOW_BYTES`] before the caller asks [`shadow_room`] again.
fn evict_unused(age: u64, limit: Option<usize>) -> u64 {
    let tick = IDLE_TICK.load(std::sync::atomic::Ordering::Relaxed);
    let mut map = LOOSE.write().unwrap_or_else(|e| e.into_inner());
    let mut used = LOOSE_USED.lock().unwrap_or_else(|e| e.into_inner());
    let mut victims: Vec<((u64, u64), u64)> = map
        .iter()
        .filter_map(|(key, shadow)| {
            // A window a list still holds, or one with writes to copy back,
            // is not idle: evicting it would drop those writes.
            if Arc::strong_count(shadow) > 1
                || !shadow.pending.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
            {
                return None;
            }
            let last = used.get(key).copied().unwrap_or(tick);
            (tick.saturating_sub(last) >= age).then_some((*key, last))
        })
        .collect();
    if let Some(limit) = limit {
        let spare = map.len().saturating_sub(limit);
        // At or below the ceiling (budget or allocation failure), every
        // idle window is a victim. Above it, only the oldest ones needed
        // to get under the ceiling go.
        if spare > 0 {
            victims.sort_unstable_by_key(|&(_, last)| last);
            victims.truncate(spare);
        }
    }
    let mut freed = 0u64;
    for (key, _) in victims {
        if let Some(shadow) = map.remove(&key) {
            freed += shadow.len;
            tracing::debug!(start = format_args!("{:#x}", key.0), len = key.1, "evicting unused loose shadow copy");
        }
        used.remove(&key);
    }
    if freed > 0 {
        used.retain(|key, _| map.contains_key(key));
    }
    freed
}

/// Releases loose windows no list, view or pending write is using. Called
/// after the old list's state is dropped (`crate::draw::State::reset`):
/// waiting for an allocation to be refused keeps the cache pinned at the
/// cap under the thousands of root views a frame. Runs past half the cap
/// or at the window ceiling; there, every unused window goes regardless of
/// age. Below that, windows idle for [`idle_frames`] ticks still go.
/// `VICTORY_IDLE_RECLAIM=0` turns it off.
pub(crate) fn let_go_idle() {
    // Registered buffers are not loose windows: their copies used to stay
    // until the title unregistered them, even when no draw read them. Sweep
    // the cold ones too, so their bytes are back for the root-view windows.
    if buffer_copy_reclaim() {
        let freed = release_unused_buffers(&mut buffers(), u64::MAX, buffer_copy_idle_ms());
        if freed != 0 {
            tracing::info!(
                freed_mb = freed >> 20,
                live_mb = SHADOW_BYTES.load(std::sync::atomic::Ordering::Relaxed) >> 20,
                "released cold registered-buffer host copies"
            );
        }
    }
    if matches!(std::env::var("VICTORY_IDLE_RECLAIM").as_deref(), Ok("0")) {
        return;
    }
    IDLE_TICK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let count = loose_len();
    let over = count >= window_limit();
    let pressured = SHADOW_BYTES.load(std::sync::atomic::Ordering::Relaxed) >= reclaim_at() || over;
    let (age, limit) = if pressured {
        (0, over.then_some(window_limit().saturating_sub(1)))
    } else {
        (idle_frames(), None)
    };
    let freed = evict_unused(age, limit);
    if freed > 0 {
        tracing::info!(
            freed_mb = freed >> 20,
            live_mb = SHADOW_BYTES.load(std::sync::atomic::Ordering::Relaxed) >> 20,
            windows = loose_len(),
            "released idle title-memory windows"
        );
    }
}

/// The copy a buffer view of `len` bytes at `address`, whose elements are
/// `element` bytes, reads: the innermost title buffer's ([`find`]), unless
/// the view does not start on an element of that copy. A host view counts
/// its first element from its buffer's start; a console view starts at any
/// address, and the title places structured views at ring positions inside
/// its big GPU heap (the meshlet culling's 456-byte constants, the colour
/// bakes' parameter blocks: refused, their slots read zeros, every meshlet
/// culled). Such a view gets a copy of its own bytes, starting at its
/// address (`true` with it), which lives while a heap slot made from the
/// view or a list holds it.
pub(crate) fn for_view(address: u64, len: u64, element: u64) -> Option<(Arc<Shadow>, bool)> {
    let shadow = find(address, len)?;
    if element == 0 || shadow.offset(address).is_multiple_of(element) {
        return Some((shadow, false));
    }
    #[cfg(feature = "diagnostics")]
    VIEWS[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    exact(address, len).map(|s| (s, true))
}

/// Asks for, and copies made of, views off their copy's elements, the
/// copies' bytes and the largest (diagnostics).
#[cfg(feature = "diagnostics")]
static VIEWS: [std::sync::atomic::AtomicU64; 4] = [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// Logs [`VIEWS`] per frame over `frames`.
#[cfg(feature = "diagnostics")]
pub(crate) fn log_views(frames: f64) {
    use std::sync::atomic::Ordering::Relaxed;
    let [asks, made, bytes, largest] = [0, 1, 2, 3].map(|i| VIEWS[i].swap(0, Relaxed));
    let live = EXACT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .1
        .values()
        .filter(|w| w.strong_count() > 0)
        .count();
    if asks > 0 {
        tracing::info!(
            "buffer views off their copy's elements: {:.0} asked for/frame, {:.0} copies made/frame ({:.1} KB), largest {largest} bytes, {live} live",
            asks as f64 / frames,
            made as f64 / frames,
            bytes as f64 / frames / 1e3
        );
    }
    let [outside, over_buffer, over_window, loose_fallback] = [
        &FIND_OUTSIDE,
        &FIND_BUFFER_BUDGET,
        &FIND_LOOSE_BUDGET,
        &FIND_BUFFER_LOOSE,
    ]
    .map(|c| c.swap(0, Relaxed));
    if outside + over_buffer + over_window + loose_fallback > 0 {
        tracing::info!(
            "root-view copies/frame: {:.0} outside title buffers, {:.0} buffer copies refused by the budget ({:.0} routed to loose windows), {:.0} windows refused by the budget",
            outside as f64 / frames,
            over_buffer as f64 / frames,
            loose_fallback as f64 / frames,
            over_window as f64 / frames
        );
    }
    let [reclaimed, reclaimed_now] = BUFFER_RECLAIMED.each_ref().map(|c| c.swap(0, Relaxed));
    if reclaimed + reclaimed_now > 0 {
        tracing::info!(
            "registered-buffer copies reclaimed: {:.1} MiB since the last line, {:.1} MiB since the start",
            reclaimed_now as f64 / (1 << 20) as f64,
            reclaimed as f64 / (1 << 20) as f64
        );
    }
    // The window cache itself: a count and byte total per frame, so a
    // leak/race shows up as growth before `shared_buffer` starts to fail.
    let (windows, bytes) = {
        let map = LOOSE.read().unwrap_or_else(|e| e.into_inner());
        (map.len(), map.values().map(|s| s.len).sum::<u64>())
    };
    if windows > 0 {
        tracing::info!(
            "loose windows: {windows}/{} ({:.1} MiB, shadow total {:.1} MiB)",
            window_limit(),
            bytes as f64 / (1 << 20) as f64,
            SHADOW_BYTES.load(Relaxed) as f64 / (1 << 20) as f64
        );
    }
    // Same counter swap, same logging window as the lines above (~5 s of
    // gameplay frames): at most one line per window, and none when no null
    // view was bound. Both WARN records are two views of one sink decision.
    let [nulls, refused, short, budget, unmapped, other] = [
        &NULL_VIEWS,
        &NULL_WINDOW_REFUSED,
        &NULL_BYTE_SHORT,
        &NULL_BUDGET,
        &NULL_UNMAPPED,
        &NULL_OTHER,
    ]
    .map(|c| c.swap(0, Relaxed));
    if nulls > 0 {
        tracing::info!(
            "[root-view] null_views={nulls} cause_window_refused={refused} cause_byte_short={short} \
             cause_budget={budget} cause_unmapped={unmapped} windows={windows}/{} loose_mb={:.1} other={other}",
            window_limit(),
            bytes as f64 / (1 << 20) as f64
        );
    }
    let (clamped, placeholder) = crate::resource::take_texcap();
    if clamped + placeholder > 0 {
        tracing::info!("texcap clamped={clamped} placeholder={placeholder}");
    }
}

/// Copies of single views' bytes ([`for_view`]), by (start, length), held
/// by the heap slots made from them and the lists that use them: a copy is
/// found again for as long as a slot shows it, so draws refresh the copy
/// the GPU reads (a capped cache dropped copies slots still showed, and a
/// new copy of the same bytes took the refreshes). With the size the map
/// is next pruned of dead entries at.
#[allow(clippy::type_complexity)]
static EXACT: Mutex<(usize, BTreeMap<(u64, u64), std::sync::Weak<Shadow>>)> = Mutex::new((0, BTreeMap::new()));

/// Per-key constructor tickets for single-view copies, as for loose windows.
static EXACT_BUILDING: PendingTickets = Mutex::new(BTreeMap::new());

fn exact(address: u64, len: u64) -> Option<Arc<Shadow>> {
    let key = (address, len);
    {
        let mut guard = EXACT.lock().unwrap_or_else(|e| e.into_inner());
        let (prune_at, map) = &mut *guard;
        if let Some(shadow) = map.get(&key).and_then(std::sync::Weak::upgrade) {
            return Some(shadow);
        }
        // Ring positions change every frame: entries die by the hundred.
        if map.len() >= *prune_at {
            map.retain(|_, w| w.strong_count() > 0);
            *prune_at = (2 * map.len()).max(1024);
        }
    }
    if !shadow_room(len.next_multiple_of(256)) {
        return None;
    }
    // The allocation used to run with EXACT held, serializing every view off
    // its elements behind it. Only the builders of this key wait on its
    // ticket; the shared buffer is made with no cache lock held.
    let ticket = pending_ticket(&EXACT_BUILDING, key);
    let _only = ticket.lock().unwrap_or_else(|e| e.into_inner());
    {
        let guard = EXACT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(shadow) = guard.1.get(&key).and_then(std::sync::Weak::upgrade) {
            drop(guard);
            drop(_only);
            return Some(shadow);
        }
    }
    let (buffer, data) = match host()?.shared_buffer(len.next_multiple_of(256)) {
        Some(allocated) => allocated,
        None => return None,
    };
    crate::host::name(&buffer, || format!("title view {address:#x}+{len:#x}"));
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() };
    let shadow = Shadow::new(buffer, data, gpu, address, len);
    let mut guard = EXACT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.1.get(&key).and_then(std::sync::Weak::upgrade) {
        // Another thread published it while we allocated; keep theirs.
        drop(guard);
        drop(shadow);
        drop(_only);
        return Some(existing);
    }
    guard.1.insert(key, Arc::downgrade(&shadow));
    drop(guard);
    drop(_only);
    #[cfg(feature = "diagnostics")]
    {
        use std::sync::atomic::Ordering::Relaxed;
        VIEWS[1].fetch_add(1, Relaxed);
        VIEWS[2].fetch_add(len, Relaxed);
        VIEWS[3].fetch_max(len, Relaxed);
    }
    Some(shadow)
}

/// Every host copy of title memory made so far (buffers and windows).
pub(crate) fn all() -> Vec<Arc<Shadow>> {
    let mut all: Vec<Arc<Shadow>> = buffers().values().filter_map(|e| e.shadow.clone()).collect();
    all.extend(LOOSE.read().unwrap_or_else(|e| e.into_inner()).values().cloned());
    all
}

/// For device-removed reports: the copy of title memory whose host range
/// starts closest below host GPU address `va`, and where `va` is in it.
pub(crate) fn near(va: u64) -> String {
    let mut all: Vec<(u64, u64, u64)> = buffers()
        .values()
        .filter_map(|e| e.shadow.as_deref().map(|s| (s.gpu, s.start, s.len)))
        .collect();
    all.extend(
        LOOSE
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(|s| (s.gpu, s.start, s.len)),
    );
    let below = all.iter().filter(|c| c.0 <= va).max();
    let above = all.iter().filter(|c| c.0 > va).min();
    let mut text = match below {
        Some(&(gpu, start, len)) => format!(
            "; the nearest title memory copy below it: {start:#x}+{len:#x} at host {gpu:#x}, offset {:#x}",
            va - gpu
        ),
        None => "; no title memory copy below it".into(),
    };
    if let Some(&(gpu, start, len)) = above {
        text.push_str(&format!(
            "; the nearest above: {start:#x}+{len:#x} at host {gpu:#x} ({} copies in all)",
            all.len()
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A per-key ticket is shared by concurrent builders of the same key and
    /// serializes them, while a different key gets its own ticket. Once the
    /// builders are done the weak map lets the key be taken again.
    #[test]
    fn pending_tickets_are_per_key_and_expire() {
        let table = Mutex::new(BTreeMap::new());
        let a = pending_ticket(&table, (1, 2));
        let b = pending_ticket(&table, (1, 2));
        let c = pending_ticket(&table, (3, 4));
        assert!(Arc::ptr_eq(&a, &b), "the same key shares one ticket");
        assert!(!Arc::ptr_eq(&a, &c), "different keys do not");
        let held = a.lock().unwrap();
        assert!(b.try_lock().is_err(), "same-key builders serialize");
        assert!(c.try_lock().is_ok(), "other keys proceed in parallel");
        drop(held);
        drop(a);
        drop(b);
        drop(c);
        let fresh = pending_ticket(&table, (1, 2));
        assert_eq!(Arc::strong_count(&fresh), 1, "an expired ticket is replaced");
    }

    #[test]
    fn card_limits_scale_with_local_vram_budget() {
        const MIB: u64 = 1 << 20;
        const GIB: u64 = 1 << 30;
        assert_eq!(default_card_limits_mb(None), (16, 512));
        assert_eq!(default_card_limits_mb(Some(8 * GIB)), (16, 512));
        assert_eq!(default_card_limits_mb(Some(12 * GIB)), (16, 512));
        assert_eq!(default_card_limits_mb(Some(13 * GIB)), (4, 2048));
        assert_eq!(default_card_limits_mb(Some(20 * GIB)), (1, 5120));
        assert_eq!(default_card_limits_mb(Some(32 * GIB)), (1, 8192));
        assert_eq!(
            resolve_card_limits(Some(32 * GIB), Some(8), Some(4096)),
            (8 * MIB, 4096 * MIB)
        );
        assert_eq!(
            resolve_card_limits(None, None, None),
            (16 * MIB, 512 * MIB)
        );
    }

    /// `find_reaching` asks for a loose window only when none of the 64
    /// nearest registered buffers holds the address. An old, wide buffer is
    /// deliberately hidden by 65 nearer small ones; this is why root views
    /// into a big title heap can get a too-short window (the reason for
    /// `find_reaching`'s `reach`).
    #[test]
    fn in_buffer_only_looks_at_the_nearest_64_buffers() {
        let address = 0x10_0000;
        let mut map = BTreeMap::new();
        map.insert((0x1000, 1), Entry { end: address + 0x100, shadow: None });
        assert!(in_buffer(&map, 0x1800));
        assert!(in_buffer(&map, address));
        assert!(!in_buffer(&map, 0x20_0000));
        for i in 0..65usize {
            let start = 0x2000 + i as u64 * 0x100;
            map.insert((start, 10 + i), Entry { end: start + 0x80, shadow: None });
        }
        assert!(
            !in_buffer(&map, address),
            "the wide buffer is past the 64 nearer entries"
        );
    }

    /// A real copy for the reclamation test (skips where there is no host).
    fn test_copy(start: u64, len: u64) -> Option<Arc<Shadow>> {
        let host = crate::host::host()?;
        let (buffer, data) = host.shared_buffer(len)?;
        // SAFETY: a live buffer.
        let gpu = unsafe { buffer.GetGPUVirtualAddress() };
        Some(Shadow::new(buffer, data, gpu, start, len))
    }

    /// Reclaiming a registered buffer's cold copy keeps its guest entry, so
    /// the next look makes a new one; copies held by a list, by a pending
    /// write, or used recently stay. The freed bytes go back to the total.
    #[test]
    fn registered_buffer_reclamation_keeps_registration_and_active_copies() {
        const SIZE: u64 = 65536;
        // `now_ms` starts at process start: give the clock a little time so
        // the "cold" copies really are older than the short test window.
        std::thread::sleep(std::time::Duration::from_millis(60));
        let now = crate::host::now_ms();
        let mut map: BTreeMap<(u64, usize), Entry> = BTreeMap::new();
        for (index, age) in [(1u64, 20_000u64), (2, 20_000), (3, 20_000), (4, 0)] {
            let start = index * SIZE;
            let Some(shadow) = test_copy(start, SIZE) else {
                return; // no host GPU here
            };
            shadow.used.store(now.saturating_sub(age), std::sync::atomic::Ordering::Relaxed);
            map.insert((start, index as usize), Entry { end: start + SIZE, shadow: Some(shadow) });
        }
        let key = |index: u64| (index * SIZE, index as usize);
        let list_pin = map[&key(2)].shadow.as_ref().unwrap().clone();
        map[&key(3)]
            .shadow
            .as_ref()
            .unwrap()
            .pending
            .lock()
            .unwrap()
            .insert((0, 8));
        let before = SHADOW_BYTES.load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(release_unused_buffers(&mut map, SIZE, 50), SIZE);
        assert_eq!(SHADOW_BYTES.load(std::sync::atomic::Ordering::Relaxed), before - SIZE);
        assert_eq!(map.len(), 4, "the registration remains");
        assert!(map[&key(1)].shadow.is_none(), "the old copy went");
        assert!(map[&key(4)].shadow.is_some(), "a recent copy stays");
        for index in 2..=3 {
            assert!(map[&key(index)].shadow.is_some(), "a pinned copy stays");
        }
        drop(list_pin);
        map[&key(3)].shadow.as_ref().unwrap().pending.lock().unwrap().clear();
        assert_eq!(release_unused_buffers(&mut map, u64::MAX, 0), 3 * SIZE);
        assert!(map.values().all(|entry| entry.shadow.is_none()));
        assert_eq!(map[&key(1)].end, 2 * SIZE, "the buffer is still registered");
    }

    /// A loose window is shared per 1 MiB cell, covers the view's reach (so
    /// a view near the end of a cell does not fault), and never grows to the
    /// 8 MiB a 4 MiB cell doubled into. A constant view's 64 KiB reach gets
    /// a whole cell of slack.
    #[test]
    fn loose_windows_cover_reach_without_doubling() {
        let mib = 1 << 20;
        // A constant view in the middle of a cell: one cell, not 4 or 8 MiB.
        let address = 3 * mib + 0x8000;
        let (start, len) = window_for(address, address + (64 << 10)).expect("a window");
        assert_eq!((start, len), (3 * mib, mib));
        assert!(start + len >= address + (64 << 10), "the reach fits");

        // A 1 MiB reach that crosses the cell's end: two cells, not four.
        let address = 3 * mib + mib / 2;
        let (start, len) = window_for(address, address + mib).expect("a window");
        assert_eq!((start, len), (3 * mib, 2 * mib));
        assert!(start + len >= address + mib, "the reach still fits");
        assert!(len <= 2 * mib, "no 8 MiB window");

        // Every other view in the same cell shares the very same window.
        let other = 3 * mib + mib / 2 + 0x1000;
        assert_eq!(window_for(other, other + mib), Some((start, len)));

        // An address at a cell start reaches exactly one cell.
        assert_eq!(window_for(4 * mib, 4 * mib + mib), Some((4 * mib, mib)));
        // Overflow is refused rather than wrapping into a tiny window.
        assert_eq!(window_for(u64::MAX - 8, u64::MAX), None);
    }

    /// The title writes a constant under a range an earlier list of the
    /// submission declared as written by shaders: the refresh before the
    /// submission runs still brings it to the copy, a shader's write still
    /// goes back, and a title write made after the refresh is not undone.
    #[test]
    fn title_writes_under_a_busy_range_are_copied() {
        let p = crate::watch::tests::pool(2);
        let len = 2 * PAGE;
        register(p, p as u64, len as u64);
        let Some(copy) = find(p as u64, len as u64) else {
            unregister(p, p as u64);
            return; // no host GPU here
        };
        let title = |at: usize| (p + at) as *mut u8;
        let host = |at: usize| copy.read_host((p + at) as u64 & !3, 1)[0].to_le_bytes()[at % 4];
        copy.update(p, len);
        // An earlier list declares all of it as written by shaders.
        copy.writing(p, len, false);
        // SAFETY: (all title reads and writes below) bytes of our pool.
        unsafe { title(PAGE + 20).write_volatile(0x55) };
        assert!(copy.update(p + PAGE + 16, 16) > 0, "the title's write is copied");
        assert_eq!(host(PAGE + 20), 0x55, "the title's constant reaches the copy");
        // The shaders run: one byte written. The title writes meanwhile.
        copy.write_host((p + 10) as u64, &[0xaa]);
        // SAFETY: a byte of our pool.
        unsafe { title(PAGE + 20).write_volatile(0x66) };
        copy.copy_back(p, len);
        // SAFETY: bytes of our pool.
        unsafe {
            assert_eq!(title(10).read_volatile(), 0xaa, "the shader's write goes back");
            assert_eq!(title(PAGE + 20).read_volatile(), 0x66, "the title's later write stays");
        }
        unregister(p, p as u64);
    }

    /// Ranges shaders write far apart are kept apart (not the copy between
    /// them); what the GPU wrote goes back once, whichever overlapping
    /// ranges declared it, and nothing else does.
    #[test]
    fn snapshots_cover_the_declared_ranges_and_writes_go_back_once() {
        let p = crate::watch::tests::pool(4);
        let len = 4 * PAGE;
        register(p, p as u64, len as u64);
        let Some(copy) = find(p as u64, len as u64) else {
            unregister(p, p as u64);
            return; // no host GPU here
        };
        copy.update(p, len);
        let bytes = |s: &Shadow| s.before.lock().unwrap().0.iter().map(|(_, b)| b.len()).sum::<usize>();
        copy.writing(p + 16, 64, false);
        copy.writing(p + 3 * PAGE, 100, false);
        assert_eq!(bytes(&copy), 164, "two segments");
        copy.writing(p + PAGE, 2 * PAGE, false);
        copy.writing(p + PAGE, PAGE, false);
        copy.writing(p + 80, 8, false);
        assert_eq!(bytes(&copy), 72 + 2 * PAGE + 100, "merged where they overlap or touch");
        // The GPU writes inside two ranges.
        copy.write_host((p + 20) as u64, &[1, 2, 3]);
        copy.write_host((p + PAGE + 5) as u64, &[9]);
        assert_eq!(copy.copy_back(p + 16, 64), 64, "the range's part of the piece");
        assert_eq!(copy.copy_back(p + PAGE, 2 * PAGE), PAGE, "the piece written");
        assert_eq!(copy.copy_back(p + PAGE, PAGE), 0, "compared once");
        assert_eq!(copy.copy_back(p + 3 * PAGE, 100), 0);
        assert_eq!(copy.copy_back(p + 80, 8), 0);
        // SAFETY: our pool.
        let title = |at: usize| unsafe { (at as *const u8).read_volatile() };
        assert_eq!([title(p + 20), title(p + 21), title(p + 22), title(p + PAGE + 5)], [1, 2, 3, 9]);
        assert_eq!(bytes(&copy), 0, "the snapshot goes with the last range");
        unregister(p, p as u64);
    }

    /// Pages shaders marked (`copy_back_marks`, `victory_shader::emit`
    /// "Write marks") go back by the bytes the GPU changed. The title writes
    /// a marked page after the copy took it (the guard saves its bytes from
    /// before) and a page nobody marked: the shader's byte and the title's
    /// both stay in the first; the second keeps the title's, and the copy's
    /// byte there (no mark) is not put back. The bits are cleared.
    #[test]
    fn marked_pages_go_back_by_the_bytes_the_gpu_changed() {
        let p = crate::watch::tests::pool(3);
        let len = 3 * PAGE;
        register(p, p as u64, len as u64);
        let (Some(copy), Some(b)) = (find(p as u64, len as u64), bitmap()) else {
            unregister(p, p as u64);
            return; // no host GPU here
        };
        let base = copy.marks.expect("tracked memory gets mark bits") as usize;
        assert_eq!(copy.mark_entry(p as u64 + PAGE as u64 + 8), Some((base as u32 + 1, 8)));
        copy.update(p, len);
        copy.writing(p, len, true);
        assert!(copy.before.lock().unwrap().0.is_empty(), "no snapshot");
        // The shaders write a byte in each page; the title writes pages 1
        // and 2 meanwhile.
        copy.write_host((p + 10) as u64, &[0xaa]);
        copy.write_host((p + PAGE + 20) as u64, &[0xbb]);
        copy.write_host((p + 2 * PAGE + 30) as u64, &[0xcc]);
        let title = |at: usize| (p + at) as *mut u8;
        // SAFETY: (title writes and reads below) bytes of our pool.
        unsafe {
            title(PAGE + 40).write_volatile(0x11);
            title(2 * PAGE + 50).write_volatile(0x22);
        }
        // The shaders marked pages 0 and 1.
        let bits = b.data as *mut u32;
        for n in [base, base + 1] {
            // SAFETY: a dword of the mapped bitmap.
            unsafe { *bits.add(n / 32) |= 1 << (n % 32) };
        }
        copy_back_marks(&[]);
        // SAFETY: bytes of our pool.
        let read = |at: usize| unsafe { title(at).read_volatile() };
        assert_eq!(read(10), 0xaa, "the shader's byte, page 0");
        assert_eq!((read(PAGE + 20), read(PAGE + 40)), (0xbb, 0x11), "both writers' bytes, page 1");
        assert_eq!((read(2 * PAGE + 30), read(2 * PAGE + 50)), (0, 0x22), "page 2 not marked");
        // SAFETY: dwords of the mapped bitmap.
        let left: u32 = (base / 32..=(base + 1) / 32).map(|w| unsafe { *bits.add(w) }).fold(0, |a, w| a | w);
        assert_eq!(left, 0, "bits cleared");
        assert_eq!(copy.copy_back(p, len), 0, "nothing kept to compare");
        unregister(p, p as u64);
    }

    /// Mark bits are handed out in runs and come back joined.
    #[test]
    fn mark_runs_are_reused_and_joined() {
        let mut m = Marks::default();
        assert_eq!((m.take(3), m.take(2)), (Some(0), Some(3)));
        m.give_back(0, 3);
        assert_eq!(m.take(1), Some(0), "first fit");
        m.give_back(3, 2);
        assert_eq!(m.free.iter().collect::<Vec<_>>(), [(&1, &4)], "3-4 joins the free 1-2");
        m.give_back(0, 1);
        assert_eq!(m.free.iter().collect::<Vec<_>>(), [(&0, &5)], "and 0 joins them");
        assert_eq!(m.take(5), Some(0));
        assert_eq!(pages(0x1_fff0, 0x20), 2, "a range across a page boundary");
        assert_eq!(pages(0x2_0000, 0x1_0000), 1);
    }
}
