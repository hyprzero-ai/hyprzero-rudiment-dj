//! Repeatable random numbers. The same seed gives the same numbers on every
//! computer, so a "random values" action can be done again, saved with its
//! seed and checked.

/// A small generator (SplitMix64). Not for secrets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Random {
    state: u64,
}
impl Random {
    /// The same seed always gives the same sequence.
    pub fn seeded(seed: u64) -> Self {
        Self { state: seed }
    }
    /// A seed that differs from call to call, for a new variation. Show it
    /// or save it as an exact JSON number to repeat the result.
    pub fn fresh_seed() -> u64 {
        use std::hash::{BuildHasher, Hasher};
        // The standard library's hasher starts from keys the system picked
        // at random.
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u32(std::process::id());
        hasher.finish() & crate::json::MAX_SAFE_INTEGER
    }
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// From 0 up to, not including, 1.
    pub fn unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
    }
    /// From `low` to `high`, in either order.
    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }
    /// One of `count` choices: 0 to `count - 1`. 0 when there is no choice.
    pub fn pick(&mut self, count: usize) -> usize {
        if count == 0 {
            return 0;
        }
        ((self.unit() * count as f64) as usize).min(count - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_gives_the_same_numbers_everywhere() {
        // The reference sequence of SplitMix64 from seed 0.
        let mut random = Random::seeded(0);
        assert_eq!(random.next_u64(), 0xE220_A839_7B1D_CDAF);
        assert_eq!(random.next_u64(), 0x6E78_9E6A_A1B9_65F4);
        let draw = |seed| {
            let mut random = Random::seeded(seed);
            (0..8)
                .map(|_| random.between(20., 20_000.))
                .collect::<Vec<_>>()
        };
        assert_eq!(draw(42), draw(42));
        assert_ne!(draw(42), draw(43));
        assert!(draw(42).iter().all(|value| (20. ..20_000.).contains(value)));
    }

    #[test]
    fn new_seeds_round_trip_as_json_numbers_and_wide_integers_as_decimal_text() {
        use crate::json::Json;
        for _ in 0..16 {
            let seed = Random::fresh_seed();
            assert!(seed < 1 << 53);
            assert_eq!(
                Json::parse(&Json::from(seed).to_string()).unwrap().as_u64(),
                Some(seed)
            );
        }
        for n in [1u64 << 53, u64::MAX] {
            assert_eq!(Json::from(n), Json::String(n.to_string()));
            assert_eq!(Json::from(n).as_u64(), Some(n));
        }
        assert_eq!(Json::from(i64::MIN).as_i64(), Some(i64::MIN));
    }

    #[test]
    fn choices_stay_in_their_range() {
        let mut random = Random::seeded(7);
        let mut seen = [false; 3];
        for _ in 0..200 {
            let unit = random.unit();
            assert!((0. ..1.).contains(&unit));
            seen[random.pick(3)] = true;
        }
        assert_eq!(seen, [true; 3]);
        assert_eq!(random.pick(0), 0);
        assert_ne!(Random::fresh_seed(), Random::fresh_seed());
    }
}
