//! Exact radius search over 64-bit perceptual hashes.
//!
//! Port of `api/services/visualHammingIndex.ts`. At most `r` changed bits leave
//! one of `r+1` disjoint bands intact, so candidates are collected from those
//! band buckets and filtered by true Hamming distance.

pub type HashWords = (u32, u32);

fn popcount32(mut value: u32) -> u32 {
    value -= (value >> 1) & 0x5555_5555;
    value = (value & 0x3333_3333) + ((value >> 2) & 0x3333_3333);
    (((value + (value >> 4)) & 0x0f0f_0f0f).wrapping_mul(0x0101_0101)) >> 24
}

pub fn hamming_distance_words(a: HashWords, b: HashWords) -> u32 {
    popcount32(a.0 ^ b.0) + popcount32(a.1 ^ b.1)
}

/// Split a 64-bit hash into the same low/high 32-bit words Node uses.
pub fn hash_words_from_u64(value: u64) -> HashWords {
    ((value & 0xffff_ffff) as u32, (value >> 32) as u32)
}

fn band_value(words: HashWords, start: u32, width: u32) -> u32 {
    let value = if start >= 32 {
        words.1 >> (start - 32)
    } else if start + width <= 32 {
        words.0 >> start
    } else {
        (words.0 >> start) | (words.1 << (32 - start))
    };
    if width == 32 {
        value
    } else {
        value & ((1u32 << width) - 1)
    }
}

struct Band {
    start: u32,
    width: u32,
    buckets: std::collections::HashMap<u32, Vec<usize>>,
}

/// Exact radius search: at most r changed bits leave one of r+1 disjoint bands intact.
pub struct VisualHammingIndex {
    bands: Vec<Band>,
    words: std::collections::HashMap<usize, HashWords>,
    radius: u32,
}

impl VisualHammingIndex {
    pub fn new(radius: u32) -> Self {
        assert!(
            radius < 16,
            "Unsupported Hamming index radius"
        );
        // Two bands also keep the zero-radius case within exact 32-bit integer arithmetic.
        let count = (radius + 1).max(2);
        let bands = (0..count)
            .map(|i| {
                let start = i * 64 / count;
                Band {
                    start,
                    width: (i + 1) * 64 / count - start,
                    buckets: std::collections::HashMap::new(),
                }
            })
            .collect();
        Self {
            bands,
            words: std::collections::HashMap::new(),
            radius,
        }
    }

    pub fn add(&mut self, id: usize, words: HashWords) {
        self.words.insert(id, words);
        for band in &mut self.bands {
            let key = band_value(words, band.start, band.width);
            band.buckets.entry(key).or_default().push(id);
        }
    }

    pub fn search(&self, words: HashWords) -> Vec<usize> {
        let mut seen = std::collections::HashSet::new();
        let mut matches = Vec::new();
        for band in &self.bands {
            let key = band_value(words, band.start, band.width);
            let Some(bucket) = band.buckets.get(&key) else {
                continue;
            };
            for &id in bucket {
                if !seen.insert(id) {
                    continue;
                }
                if hamming_distance_words(words, self.words[&id]) <= self.radius {
                    matches.push(id);
                }
            }
        }
        matches
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_unsigned_bits_across_both_words() {
        assert_eq!(
            hamming_distance_words((0, 0), (0xffff_ffff, 0xffff_ffff)),
            64
        );
        assert_eq!(
            hamming_distance_words((0x8000_0000, 0), (0, 0x8000_0000)),
            2
        );
        assert_eq!(
            hamming_distance_words((0xffff_ffff, 0x8000_0000), (0xffff_ffff, 0x8000_0000)),
            0
        );
    }

    #[test]
    fn matches_exhaustive_search_at_every_supported_radius() {
        let mut seed: u32 = 1_234_567_89;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let mut data: Vec<u64> = (0..80)
            .map(|_| ((random() as u64) << 32) | (random() as u64))
            .collect();
        for bit in 0..64 {
            data.push((1u64 << bit).wrapping_sub(1));
        }
        for radius in 0..16u32 {
            let mut index = VisualHammingIndex::new(radius);
            for (id, value) in data.iter().enumerate() {
                index.add(id, hash_words_from_u64(*value));
            }
            for &query in &data {
                let expected: Vec<usize> = data
                    .iter()
                    .enumerate()
                    .filter_map(|(id, value)| {
                        if (value ^ query).count_ones() <= radius {
                            Some(id)
                        } else {
                            None
                        }
                    })
                    .collect();
                let mut got = index.search(hash_words_from_u64(query));
                got.sort_unstable();
                assert_eq!(got, expected, "radius={radius}");
            }
        }
    }
}
