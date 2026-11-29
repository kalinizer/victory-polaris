//! Image-store Inf/NaN scrub policy.
//!
//! On by default (`VICTORY_NAN_SCRUB=0` restores the older pass-through).
//! `VICTORY_SCRUB_KEEP_INT=0` zeroes integer-built channels again. Both are
//! cached once per process, like `VICTORY_JOIN_FIX`, and both are part of the
//! shader-cache key (the whole `victory-shader/src` tree is hashed).

use crate::gfx10::{Fields, Operand};
use crate::ir::{Inst, Program, Value};
/// Whether an image store's float words have their Inf/NaN words zeroed. On
/// by default, as in the newer translator; `VICTORY_NAN_SCRUB=0` restores this
/// tree's earlier pass-through. Part of the shader-cache key: the whole
/// `victory-shader/src` tree is hashed, so either switch re-translates.
pub(crate) fn nan_scrub() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| match std::env::var("VICTORY_NAN_SCRUB") {
        Ok(value) => value.trim() != "0",
        Err(_) => true,
    })
}

#[cfg(test)]
thread_local! {
    /// Test override for [`scrub_keep_int`] (`None`: read the environment).
    pub(crate) static TEST_SCRUB_KEEP_INT: std::cell::Cell<Option<bool>> =
        const { std::cell::Cell::new(None) };
}

/// `VICTORY_SCRUB_KEEP_INT` (on by default): an image store keeps a channel
/// whose word came from integer operations / bit patterns (packed R9G9B9E5
/// radiance, R32_UINT masks) instead of letting the NaN scrub read its all-set
/// exponent as Inf/NaN and zero it. `=0` restores the scrub's zeroing for A/B.
pub(crate) fn scrub_keep_int() -> bool {
    #[cfg(test)]
    if let Some(v) = TEST_SCRUB_KEEP_INT.get() {
        return v;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| match std::env::var("VICTORY_SCRUB_KEEP_INT") {
        Ok(value) => value.trim() != "0",
        Err(_) => true,
    })
}

/// The instruction defining `v`, if any.
pub(crate) fn value_def<'a>(p: &'a Program, v: Value) -> Option<&'a Inst> {
    p.blocks
        .iter()
        .find_map(|b| b.insts.iter().find(|i| i.writes.iter().any(|&(_, w)| w == v)))
}

/// Whether `o` is a demonstrably integer constant (a small integer, not a
/// float word such as 1.0).
fn integer_operand(p: &Program, inst: &Inst, o: &Operand, depth: u8) -> bool {
    match *o {
        Operand::Vector { reg, .. } => {
            inst.read(crate::ir::Reg::V(reg)).is_some_and(|v| integer_built(p, v, depth + 1))
        }
        Operand::Const(k) => crate::resource::inline(k).is_some_and(|k| k <= 0xFF),
        Operand::Literal(k) => k <= 0xFF,
        _ => false,
    }
}

/// Integer (bit-pattern) operations whose result is an integer word rather
/// than an IEEE-754 float.
fn integer_op(name: &str) -> bool {
    matches!(
        name,
        "v_lshlrev_b32"
            | "v_lshrrev_b32"
            | "v_ashrrev_i32"
            | "v_and_b32"
            | "v_or_b32"
            | "v_xor_b32"
            | "v_add_nc_u32"
            | "v_sub_nc_u32"
            | "v_subrev_nc_u32"
            | "v_add3_u32"
            | "v_add_co_u32"
            | "v_sub_co_u32"
            | "v_subrev_co_u32"
            | "v_mul_lo_u32"
            | "v_mul_hi_u32"
            | "v_min_u32"
            | "v_max_u32"
            | "v_bfi_b32"
            | "v_bfe_u32"
            | "v_bfe_i32"
            | "v_ffs_u32"
            | "v_fls_u32"
            | "s_lshl_b32"
            | "s_lshr_b32"
            | "s_ashr_i32"
            | "s_and_b32"
            | "s_or_b32"
            | "s_xor_b32"
            | "s_add_u32"
            | "s_sub_u32"
            | "v_cvt_u32_f32"
            | "v_cvt_i32_f32"
    )
}

/// Whether `v` was built by integer operations / bit patterns rather than
/// float arithmetic, so an all-set exponent is data and not Inf/NaN. This is
/// the console-IR counterpart of the newer translator's DXIL-value analysis:
/// this tree's bitcode module keeps its instruction graph private, so the
/// check runs on the IR the emitter already holds. As there, a select is
/// integer only when *both* sides are (#364): a pick between integer bits and
/// a float keeps its scrub.
pub(crate) fn integer_built(p: &Program, v: Value, depth: u8) -> bool {
    if depth > 4 {
        return false;
    }
    let Some(inst) = value_def(p, v) else {
        return false;
    };
    let name = inst.name();
    let Fields::Valu(vf) = &inst.fields else {
        // An LDS word a read-modify-write has touched holds a bitmask, not a
        // float: the tile-mask stores build it with `ds_or_b32` and friends.
        if name.starts_with("ds_load") {
            if let Fields::Ds {
                addr: Some(Operand::Vector { reg, .. }),
                ..
            } = &inst.fields
                && let Some(slot) = inst.read(crate::ir::Reg::V(*reg))
            {
                return p.blocks.iter().flat_map(|b| &b.insts).any(|other| {
                    matches!(
                        other.name(),
                        "ds_or_b32"
                            | "ds_and_b32"
                            | "ds_xor_b32"
                            | "ds_add_u32"
                            | "ds_sub_u32"
                            | "ds_inc_u32"
                            | "ds_dec_u32"
                    ) && match &other.fields {
                        Fields::Ds {
                            addr: Some(Operand::Vector { reg: r, .. }),
                            ..
                        } => other.read(crate::ir::Reg::V(*r)) == Some(slot),
                        _ => false,
                    }
                });
            }
        }
        return false;
    };
    if name == "v_cndmask_b32" {
        return vf.src.len() >= 2
            && integer_operand(p, inst, &vf.src[0], depth)
            && integer_operand(p, inst, &vf.src[1], depth);
    }
    if matches!(name, "v_mov_b32" | "s_mov_b32") {
        return vf
            .src
            .first()
            .is_some_and(|o| integer_operand(p, inst, o, depth));
    }
    if !integer_op(name) {
        return false;
    }
    // `or(x, 0x8000_0000)` sets a float's sign bit; it is not a packed integer.
    !vf.src.iter().any(|o| match *o {
        Operand::Literal(k) => k == 0x8000_0000,
        Operand::Const(k) => crate::resource::inline(k) == Some(0x8000_0000),
        _ => false,
    })
}

/// Whether a store channel keeps its bits instead of being scrubbed. 16-bit
/// channels are float halves, so they always keep the scrub even when the
/// switch is on.
pub(crate) fn keep_store_channel(p: &Program, source: Value, d16: bool, keep_int: bool) -> bool {
    !d16 && keep_int && integer_built(p, source, 0)
}

