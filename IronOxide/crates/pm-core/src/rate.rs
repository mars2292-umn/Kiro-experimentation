//! The arithmetic of the rate behaviour (stage E4; tasks 19.1 to 19.4), in
//! integers: no floating point is used anywhere in the therapy (PM15, PM16,
//! PM14.6).
//!
//! A rate is held in micro-pulses per minute (µppm): 60 ppm is 60,000,000.
//! An interval of i microseconds is the rate 6 × 10^13 / i, so a rate and
//! an interval convert into each other with an error under 1 µppm and
//! under 1 µs for every programmable value.

use crate::params::{ActivityThreshold, Params};

// The App_Prover's view operator (`@`) in the contracts below.
#[cfg(creusot)]
#[allow(unused_imports)]
use creusot_std::model::View;

/// The rate arithmetic for the App_Prover (the audit of 2026-12-05,
/// finding 103): each function below is its formula here, over the
/// integers, and the bounds PM15.3 to PM15.6, PM16.3 and PM14.6 state are
/// contracts on the functions.
#[cfg(creusot)]
pub mod spec {
    use crate::params::{ActivityThreshold, Params};
    use creusot_std::logic::Int;
    use creusot_std::macros::{logic, pearlite};
    use creusot_std::model::View;

    /// The rate of an interval, in µppm ([`super::rate_of`]).
    #[logic(open)]
    pub fn rate(i: Int) -> Int {
        pearlite! {
            if i == 0 { 0 }
            else if 60_000_000_000_000 / i > 4_294_967_295 { 4_294_967_295 }
            else { 60_000_000_000_000 / i }
        }
    }

    /// The interval of a rate ([`super::interval_of`]).
    #[logic(open)]
    pub fn interval(r: Int) -> Int {
        pearlite! {
            if r == 0 { 4_294_967_295 }
            else if 60_000_000_000_000 / r > 4_294_967_295 { 4_294_967_295 }
            else { 60_000_000_000_000 / r }
        }
    }

    /// The activity value of an Activity Threshold ([`super::threshold`]).
    #[logic(open)]
    pub fn threshold(t: ActivityThreshold) -> Int {
        pearlite! {
            match t {
                ActivityThreshold::VLow => 31,
                ActivityThreshold::Low => 63,
                ActivityThreshold::MedLow => 95,
                ActivityThreshold::Med => 127,
                ActivityThreshold::MedHigh => 159,
                ActivityThreshold::High => 191,
                ActivityThreshold::VHigh => 223,
            }
        }
    }

    /// The Response Factor as the formula uses it: 16 at most.
    #[logic(open)]
    pub fn factor(p: Params) -> Int {
        pearlite! { if p.response_factor@ > 16 { 16 } else { p.response_factor@ } }
    }

    /// The rise of the target above the LRL rate, before it is held to the
    /// MSR.
    #[logic(open)]
    pub fn rise(p: Params, a: Int) -> Int {
        pearlite! {
            (rate(p.msr@) - rate(p.lrl@)) * (a - threshold(p.activity_threshold)) * factor(p)
                / ((255 - threshold(p.activity_threshold)) * 16)
        }
    }

    /// The target rate for an activity value ([`super::target`]).
    #[logic(open)]
    pub fn target(p: Params, a: Int) -> Int {
        pearlite! {
            if rate(p.msr@) <= rate(p.lrl@) || a <= threshold(p.activity_threshold) { rate(p.lrl@) }
            else if rate(p.lrl@) + rise(p, a) > rate(p.msr@) { rate(p.msr@) }
            else { rate(p.lrl@) + rise(p, a) }
        }
    }

    /// A product with a factor that is not negative keeps the order.
    #[logic]
    #[creusot_std::macros::requires(0 <= k && x <= y)]
    #[creusot_std::macros::ensures(x * k <= y * k && k * x <= k * y)]
    pub fn mul_mono(x: Int, y: Int, k: Int) {}

    /// A quotient by a positive divisor keeps the order.
    #[logic]
    #[creusot_std::macros::requires(0 < d && x <= y)]
    #[creusot_std::macros::ensures(x / d <= y / d)]
    pub fn div_mono(x: Int, y: Int, d: Int) {}

    /// The rise is not negative and does not fall as the activity above
    /// the threshold (`x` to `y`) or the factor (`f` to `g`) rises.
    #[logic]
    #[creusot_std::macros::requires(0 <= d && 0 <= x && x <= y && 0 <= f && f <= g && 0 < den)]
    #[creusot_std::macros::ensures(0 <= d * x * f / den && d * x * f / den <= d * y * g / den)]
    pub fn rise_mono(d: Int, x: Int, y: Int, f: Int, g: Int, den: Int) {
        let _ = mul_mono(0, x, d);
        let _ = mul_mono(0, y, d);
        let _ = mul_mono(x, y, d);
        let _ = mul_mono(0, d * x, f);
        let _ = mul_mono(d * x, d * y, f);
        let _ = mul_mono(f, g, d * y);
        let _ = div_mono(0, d * x * f, den);
        let _ = div_mono(d * x * f, d * y * g, den);
    }

    /// PM15.4: the target does not fall as the activity rises.
    #[logic]
    #[creusot_std::macros::requires(0 <= a && a <= b && b <= 255)]
    #[creusot_std::macros::ensures(target(p, a) <= target(p, b))]
    pub fn target_rises_with_activity(p: Params, a: Int, b: Int) {
        pearlite! {
            if rate(p.msr@) > rate(p.lrl@) && b > threshold(p.activity_threshold) {
                if a > threshold(p.activity_threshold) {
                    rise_mono(rate(p.msr@) - rate(p.lrl@), a - threshold(p.activity_threshold), b - threshold(p.activity_threshold), factor(p), factor(p), (255 - threshold(p.activity_threshold)) * 16)
                } else {
                    rise_mono(rate(p.msr@) - rate(p.lrl@), b - threshold(p.activity_threshold), b - threshold(p.activity_threshold), factor(p), factor(p), (255 - threshold(p.activity_threshold)) * 16)
                }
            }
        }
    }

    /// PM15.4: the target does not fall as the Response Factor rises.
    #[logic]
    #[creusot_std::macros::requires(0 <= a && a <= 255)]
    #[creusot_std::macros::requires(p.lrl == q.lrl && p.msr == q.msr && p.activity_threshold == q.activity_threshold)]
    #[creusot_std::macros::requires(p.response_factor@ <= q.response_factor@)]
    #[creusot_std::macros::ensures(target(p, a) <= target(q, a))]
    pub fn target_rises_with_factor(p: Params, q: Params, a: Int) {
        pearlite! {
            if rate(p.msr@) > rate(p.lrl@) && a > threshold(p.activity_threshold) {
                rise_mono(rate(p.msr@) - rate(p.lrl@), a - threshold(p.activity_threshold), a - threshold(p.activity_threshold), factor(p), factor(q), (255 - threshold(p.activity_threshold)) * 16)
            }
        }
    }

    /// The rate `sensor_next` starts from: `current` held within the LRL
    /// and MSR rates.
    #[logic(open)]
    pub fn held(p: Params, current: Int) -> Int {
        pearlite! {
            if current < rate(p.lrl@) { rate(p.lrl@) }
            else if current > rate(p.msr@) { rate(p.msr@) }
            else { current }
        }
    }

    /// The step of one period of `control` that crosses the range from the
    /// LRL rate to the MSR rate in `time` microseconds: 1 µppm at least;
    /// the whole range where `time` is 0.
    #[logic(open)]
    pub fn step(p: Params, time: Int) -> Int {
        pearlite! {
            if time == 0 {
                if rate(p.msr@) - rate(p.lrl@) == 0 { 1 } else { rate(p.msr@) - rate(p.lrl@) }
            } else if (rate(p.msr@) - rate(p.lrl@)) * 20_000 / time == 0 { 1 }
            else { (rate(p.msr@) - rate(p.lrl@)) * 20_000 / time }
        }
    }

    /// The lower bound Rate Smoothing Up puts on an interval.
    #[logic(open)]
    pub fn smooth_lo(last: Int, up: Int) -> Int {
        pearlite! { last - last * (if up > 100 { 100 } else { up }) / 100 }
    }

    /// The upper bound Rate Smoothing Down puts on an interval.
    #[logic(open)]
    pub fn smooth_hi(last: Int, down: Int) -> Int {
        pearlite! { last + last * (if down > 100 { 100 } else { down }) / 100 }
    }
}

/// The period of `control`, in microseconds: the sensor rate moves one
/// step in each (design, Table 2).
pub const CONTROL_PERIOD_US: u32 = 20_000;
/// PM-PAR-12: sense edges of a Chamber no further apart than this,
/// throughout a cycle, are continuous noise.
pub const NOISE_INTERVAL_US: u32 = 100_000;
/// PM-PAR-13: the value of the detection counter at which the onset of an
/// atrial tachycardia is detected.
pub const ATR_COUNT: u8 = 8;
/// PM-PAR-14: the largest activity value.
pub const ACTIVITY_MAX: u32 = 255;

const MICRO_PER_MINUTE: u64 = 60_000_000_000_000;

/// The rate of an interval, in µppm (the largest a `u32` holds for an
/// interval too short to have one; 0 for no interval).
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ == spec::rate(interval_us@)))]
#[inline(always)]
#[must_use]
pub const fn rate_of(interval_us: u32) -> u32 {
    if interval_us == 0 {
        return 0;
    }
    let r = MICRO_PER_MINUTE / interval_us as u64;
    if r > u32::MAX as u64 {
        u32::MAX
    } else {
        r as u32
    }
}

/// The interval of a rate in µppm, in microseconds (the largest a `u32`
/// holds for a rate too low to have one).
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ == spec::interval(rate_uppm@)))]
#[inline(always)]
#[must_use]
pub const fn interval_of(rate_uppm: u32) -> u32 {
    if rate_uppm == 0 {
        return u32::MAX;
    }
    let i = MICRO_PER_MINUTE / rate_uppm as u64;
    if i > u32::MAX as u64 {
        u32::MAX
    } else {
        i as u32
    }
}

/// The activity value of an Activity Threshold: the seven thresholds are
/// evenly spaced over the range of the activity value (PM15.4): 31, 63, 95,
/// 127, 159, 191, 223.
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ == spec::threshold(t)))]
#[inline(always)]
#[must_use]
pub const fn threshold(t: ActivityThreshold) -> u32 {
    let k = match t {
        ActivityThreshold::VLow => 1,
        ActivityThreshold::Low => 2,
        ActivityThreshold::MedLow => 3,
        ActivityThreshold::Med => 4,
        ActivityThreshold::MedHigh => 5,
        ActivityThreshold::High => 6,
        ActivityThreshold::VHigh => 7,
    };
    ACTIVITY_MAX * k / 8
}

/// The target rate for an activity value, in µppm (PM15.3, PM15.4): the
/// LRL at or below the Activity Threshold; above it the LRL plus
/// (MSR − LRL) × e × f / 16, where e is the activity above the threshold as
/// a fraction of the range above it and f the Response Factor; never above
/// the MSR, never below the LRL.
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ == spec::target(*p, activity@)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(spec::rate(p.lrl@) <= result@))]
#[cfg_attr(creusot, creusot_std::macros::ensures(spec::rate(p.msr@) > spec::rate(p.lrl@) ==> result@ <= spec::rate(p.msr@)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(activity@ <= spec::threshold(p.activity_threshold) ==> result@ == spec::rate(p.lrl@)))]
#[inline(always)]
#[must_use]
pub const fn target(p: &Params, activity: u8) -> u32 {
    let low = rate_of(p.lrl);
    let high = rate_of(p.msr);
    let thr = threshold(p.activity_threshold);
    let a = activity as u32;
    if high <= low || a <= thr {
        return low;
    }
    let factor = if p.response_factor > 16 { 16 } else { p.response_factor as u64 };
    let span = (high - low) as u64;
    let above = (a - thr) as u64;
    let num = span * above * factor;
    let den = (ACTIVITY_MAX - thr) as u64 * 16;
    let rise = num / den;
    #[cfg(creusot)]
    {
        creusot_std::macros::proof_assert!(factor@ == spec::factor(*p));
        creusot_std::macros::proof_assert!(span@ == spec::rate(p.msr@) - spec::rate(p.lrl@));
        creusot_std::macros::proof_assert!(above@ == activity@ - spec::threshold(p.activity_threshold));
        creusot_std::macros::proof_assert!(num@ == span@ * above@ * factor@);
        creusot_std::macros::proof_assert!(den@ == (255 - spec::threshold(p.activity_threshold)) * 16);
        creusot_std::macros::proof_assert!(rise@ == num@ / den@);
        creusot_std::macros::proof_assert!(rise@ == spec::rise(*p, activity@));
    }
    let t = low as u64 + rise;
    if t > high as u64 {
        high
    } else {
        t as u32
    }
}

/// The rate one period of `control` after `current`, in µppm (PM15.5,
/// PM15.6): toward the target by at most the step that takes the rate from
/// the LRL to the MSR in the Reaction Time when rising, and from the MSR to
/// the LRL in the Recovery Time when falling; within the LRL and the MSR
/// whatever `current` was.
#[cfg_attr(creusot, creusot_std::macros::ensures(spec::rate(p.lrl@) <= result@))]
#[cfg_attr(creusot, creusot_std::macros::ensures(spec::rate(p.msr@) > spec::rate(p.lrl@) ==> result@ <= spec::rate(p.msr@)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(spec::rate(p.msr@) > spec::rate(p.lrl@) ==> result@ - spec::held(*p, current@) <= spec::step(*p, p.reaction_time@)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(spec::rate(p.msr@) > spec::rate(p.lrl@) ==> spec::held(*p, current@) - result@ <= spec::step(*p, p.recovery_time@)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(spec::rate(p.msr@) > spec::rate(p.lrl@) && spec::held(*p, current@) <= spec::target(*p, activity@) ==> spec::held(*p, current@) <= result@ && result@ <= spec::target(*p, activity@)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(spec::rate(p.msr@) > spec::rate(p.lrl@) && spec::held(*p, current@) >= spec::target(*p, activity@) ==> spec::target(*p, activity@) <= result@ && result@ <= spec::held(*p, current@)))]
#[inline(always)]
#[must_use]
pub const fn sensor_next(p: &Params, current: u32, activity: u8) -> u32 {
    let low = rate_of(p.lrl);
    let high = rate_of(p.msr);
    if high <= low {
        return low;
    }
    let cur = if current < low {
        low
    } else if current > high {
        high
    } else {
        current
    };
    let goal = target(p, activity);
    let span = (high - low) as u64 * CONTROL_PERIOD_US as u64;
    if goal > cur {
        let step = if p.reaction_time == 0 { (high - low) as u64 } else { span / p.reaction_time as u64 };
        let step = if step == 0 { 1 } else { step };
        let next = cur as u64 + step;
        if next > goal as u64 {
            goal
        } else {
            next as u32
        }
    } else {
        let step = if p.recovery_time == 0 { (high - low) as u64 } else { span / p.recovery_time as u64 };
        let step = if step == 0 { 1 } else { step };
        if (cur - goal) as u64 <= step {
            goal
        } else {
            cur - step as u32
        }
    }
}

/// The interval of the Fallback rate `elapsed_us` after Fallback began
/// (PM14.6): the rate falls in a straight line from that of `from_us`, the
/// cycle at which Fallback began, to the LRL over the Fallback Time, and
/// stays at the LRL after it. Never longer than the LRL interval.
#[cfg_attr(creusot, creusot_std::macros::ensures(result@ <= p.lrl@))]
#[cfg_attr(creusot, creusot_std::macros::ensures(elapsed_us@ >= p.atr_fallback_time@ ==> result == p.lrl))]
#[inline(always)]
#[must_use]
pub const fn fallback_interval(p: &Params, from_us: u32, elapsed_us: u32) -> u32 {
    let low = rate_of(p.lrl);
    let start = rate_of(from_us);
    if start <= low || p.atr_fallback_time == 0 || elapsed_us >= p.atr_fallback_time {
        return p.lrl;
    }
    let fallen = (start - low) as u64 * elapsed_us as u64 / p.atr_fallback_time as u64;
    let rate = start - fallen as u32;
    let i = interval_of(rate);
    if i > p.lrl {
        p.lrl
    } else {
        i
    }
}

/// An interval kept within the Rate Smoothing percentages of the cycle
/// before it (PM16.3): not shorter than the cycle less the Up percentage
/// of it, not longer than the cycle plus the Down percentage of it. A
/// percentage of 0 is Rate Smoothing off in its direction.
#[cfg_attr(creusot, creusot_std::macros::ensures(up@ != 0 ==> result@ >= spec::smooth_lo(last_cycle_us@, up@)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(down@ != 0 ==> result@ <= spec::smooth_hi(last_cycle_us@, down@)))]
#[cfg_attr(creusot, creusot_std::macros::ensures(up@ == 0 && down@ == 0 ==> result == interval_us))]
#[cfg_attr(creusot, creusot_std::macros::ensures(spec::smooth_lo(last_cycle_us@, up@) <= interval_us@ && interval_us@ <= spec::smooth_hi(last_cycle_us@, down@) ==> result == interval_us))]
#[inline(always)]
#[must_use]
pub const fn smoothed(interval_us: u32, last_cycle_us: u32, up: u8, down: u8) -> u32 {
    let up_pc = if up > 100 { 100 } else { up as u64 };
    let down_pc = if down > 100 { 100 } else { down as u64 };
    let lo = last_cycle_us as u64 - last_cycle_us as u64 * up_pc / 100;
    let hi = last_cycle_us as u64 + last_cycle_us as u64 * down_pc / 100;
    if up != 0 && (interval_us as u64) < lo {
        lo as u32
    } else if down != 0 && interval_us as u64 > hi {
        if hi > u32::MAX as u64 {
            u32::MAX
        } else {
            hi as u32
        }
    } else {
        interval_us
    }
}
