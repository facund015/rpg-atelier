use rand::Rng;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DiceError {
    #[error("dice expression must not be empty")]
    EmptyExpression,
    #[error("invalid dice syntax near '{0}'")]
    InvalidSyntax(String),
    #[error("invalid die count or sides in '{0}'")]
    InvalidBounds(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepSelector {
    All,
    Highest(u32),
    Lowest(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Term {
    Dice {
        sign: i32,
        count: u32,
        sides: u32,
        keep: KeepSelector,
    },
    Constant(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolDirectives {
    pub keep_highest: Option<u32>,
    pub exclude_face: Option<i32>,
    pub compute_effect: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiceExpression {
    pub raw: String,
    pub terms: Vec<Term>,
    pub pool: Option<PoolDirectives>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DieRoll {
    pub sides: u32,
    pub value: i32,
    pub kept: bool,
    pub excluded: bool,
    pub sign: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollOutcome {
    pub expression: String,
    pub rolls: Vec<DieRoll>,
    pub modifier: i32,
    pub total: i32,
    pub effect_sides: Option<u32>,
    pub excluded_face: Option<i32>,
    pub excluded_count: usize,
}

impl RollOutcome {
    pub fn summary(&self) -> String {
        let dice_parts: Vec<String> = self
            .rolls
            .iter()
            .map(|r| {
                let prefix = if r.sign < 0 { "-" } else { "" };
                if r.excluded {
                    format!("!{prefix}d{}:{}!", r.sides, r.value)
                } else if r.kept {
                    format!("{prefix}d{}:{}", r.sides, r.value)
                } else {
                    format!("~{prefix}d{}:{}~", r.sides, r.value)
                }
            })
            .collect();

        let mod_part = if self.modifier > 0 {
            format!(" + {}", self.modifier)
        } else if self.modifier < 0 {
            format!(" - {}", self.modifier.abs())
        } else {
            String::new()
        };

        let mut out = format!(
            "{} => [{}]{} = {}",
            self.expression,
            dice_parts.join(", "),
            mod_part,
            self.total
        );
        if let Some(effect) = self.effect_sides {
            out.push_str(&format!(" | Effect d{effect}"));
        }
        if self.excluded_count > 0 {
            if let Some(face) = self.excluded_face {
                out.push_str(&format!(" | Excluded({face}): {}", self.excluded_count));
            } else {
                out.push_str(&format!(" | Excluded: {}", self.excluded_count));
            }
        }
        out
    }
}

pub fn parse_expression(input: &str) -> Result<DiceExpression, DiceError> {
    let compact: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.is_empty() {
        return Err(DiceError::EmptyExpression);
    }

    if compact.len() >= 5 && compact[..5].eq_ignore_ascii_case("pool(") {
        return parse_pool_expression(&compact);
    }

    let terms = parse_plain_terms(&compact)?;
    Ok(DiceExpression {
        raw: compact,
        terms,
        pool: None,
    })
}

fn parse_pool_expression(compact: &str) -> Result<DiceExpression, DiceError> {
    if !compact.ends_with(')') {
        return Err(DiceError::InvalidSyntax(compact.to_string()));
    }
    let body = &compact[5..compact.len() - 1];
    let mut parts = body.split(';');
    let inner = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| DiceError::InvalidSyntax(compact.to_string()))?;

    let terms = parse_plain_terms(inner)?;
    if !terms.iter().any(|t| matches!(t, Term::Dice { .. })) {
        return Err(DiceError::InvalidSyntax(compact.to_string()));
    }

    let mut pool = PoolDirectives {
        keep_highest: None,
        exclude_face: None,
        compute_effect: false,
    };

    for dir in parts {
        if dir.is_empty() {
            return Err(DiceError::InvalidSyntax(compact.to_string()));
        }
        let lower = dir.to_ascii_lowercase();
        if let Some(val) = lower.strip_prefix("keep=") {
            let k: u32 = val
                .parse()
                .map_err(|_| DiceError::InvalidSyntax(dir.to_string()))?;
            if k == 0 {
                return Err(DiceError::InvalidBounds(dir.to_string()));
            }
            pool.keep_highest = Some(k);
        } else if let Some(val) = lower.strip_prefix("exclude=") {
            let face: i32 = val
                .parse()
                .map_err(|_| DiceError::InvalidSyntax(dir.to_string()))?;
            if face <= 0 {
                return Err(DiceError::InvalidBounds(dir.to_string()));
            }
            pool.exclude_face = Some(face);
        } else if lower == "effect" {
            pool.compute_effect = true;
        } else {
            return Err(DiceError::InvalidSyntax(dir.to_string()));
        }
    }

    Ok(DiceExpression {
        raw: compact.to_string(),
        terms,
        pool: Some(pool),
    })
}

fn parse_plain_terms(compact: &str) -> Result<Vec<Term>, DiceError> {
    let mut terms = Vec::new();
    let bytes = compact.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let mut sign = 1i32;
        if bytes[i] == b'+' {
            if i == 0 && bytes.len() == 1 {
                return Err(DiceError::InvalidSyntax(compact.to_string()));
            }
            i += 1;
        } else if bytes[i] == b'-' {
            sign = -1;
            i += 1;
        } else if i > 0 {
            return Err(DiceError::InvalidSyntax(compact[i..].to_string()));
        }

        if i >= bytes.len() {
            return Err(DiceError::InvalidSyntax(compact.to_string()));
        }

        let start = i;
        while i < bytes.len() && bytes[i] != b'+' && bytes[i] != b'-' {
            i += 1;
        }
        let token = &compact[start..i];
        if token.is_empty() {
            return Err(DiceError::InvalidSyntax(compact.to_string()));
        }

        terms.push(parse_term(sign, token)?);
    }

    Ok(terms)
}

fn parse_term(sign: i32, token: &str) -> Result<Term, DiceError> {
    let lower = token.to_ascii_lowercase();
    if let Some(d_idx) = lower.find('d') {
        let count_str = &lower[..d_idx];
        let rest = &lower[d_idx + 1..];
        if rest.is_empty() {
            return Err(DiceError::InvalidSyntax(token.to_string()));
        }

        let count: u32 = if count_str.is_empty() {
            1
        } else {
            count_str
                .parse()
                .map_err(|_| DiceError::InvalidSyntax(token.to_string()))?
        };

        let (sides_str, keep) = if let Some(kh_idx) = rest.find("kh") {
            let k_str = &rest[kh_idx + 2..];
            let k: u32 = k_str
                .parse()
                .map_err(|_| DiceError::InvalidSyntax(token.to_string()))?;
            (&rest[..kh_idx], KeepSelector::Highest(k))
        } else if let Some(kl_idx) = rest.find("kl") {
            let k_str = &rest[kl_idx + 2..];
            let k: u32 = k_str
                .parse()
                .map_err(|_| DiceError::InvalidSyntax(token.to_string()))?;
            (&rest[..kl_idx], KeepSelector::Lowest(k))
        } else {
            (rest, KeepSelector::All)
        };

        let sides: u32 = sides_str
            .parse()
            .map_err(|_| DiceError::InvalidSyntax(token.to_string()))?;

        if count == 0 || count > 1_000 || sides == 0 || sides > 10_000 {
            return Err(DiceError::InvalidBounds(token.to_string()));
        }

        match keep {
            KeepSelector::All => {}
            KeepSelector::Highest(k) | KeepSelector::Lowest(k) => {
                if k == 0 || k > count {
                    return Err(DiceError::InvalidBounds(token.to_string()));
                }
            }
        }

        Ok(Term::Dice {
            sign,
            count,
            sides,
            keep,
        })
    } else {
        let value: i32 = lower
            .parse()
            .map_err(|_| DiceError::InvalidSyntax(token.to_string()))?;
        Ok(Term::Constant(sign * value))
    }
}

pub fn evaluate(input: &str) -> Result<RollOutcome, DiceError> {
    let mut rng = rand::thread_rng();
    evaluate_with_rng(input, &mut rng)
}

pub fn evaluate_with_rng<R: Rng + ?Sized>(
    input: &str,
    rng: &mut R,
) -> Result<RollOutcome, DiceError> {
    let expr = parse_expression(input)?;
    let mut all_rolls = Vec::new();
    let mut modifier = 0i32;
    let mut total = 0i32;

    for term in expr.terms {
        match term {
            Term::Constant(c) => {
                modifier += c;
                total += c;
            }
            Term::Dice {
                sign,
                count,
                sides,
                keep,
            } => {
                let mut term_rolls: Vec<(usize, i32)> = (0..count as usize)
                    .map(|idx| (idx, rng.gen_range(1..=sides as i32)))
                    .collect();

                let mut kept_flags = vec![true; count as usize];
                match keep {
                    KeepSelector::All => {}
                    KeepSelector::Highest(k) => {
                        kept_flags.fill(false);
                        let mut sorted = term_rolls.clone();
                        sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                        for (orig_idx, _) in sorted.into_iter().take(k as usize) {
                            kept_flags[orig_idx] = true;
                        }
                    }
                    KeepSelector::Lowest(k) => {
                        kept_flags.fill(false);
                        let mut sorted = term_rolls.clone();
                        sorted.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
                        for (orig_idx, _) in sorted.into_iter().take(k as usize) {
                            kept_flags[orig_idx] = true;
                        }
                    }
                }

                for ((_, value), kept) in term_rolls.drain(..).zip(kept_flags) {
                    if kept && expr.pool.is_none() {
                        total += sign * value;
                    }
                    all_rolls.push(DieRoll {
                        sides,
                        value,
                        kept,
                        excluded: false,
                        sign,
                    });
                }
            }
        }
    }

    let mut outcome = RollOutcome {
        expression: expr.raw,
        rolls: all_rolls,
        modifier,
        total,
        effect_sides: None,
        excluded_face: None,
        excluded_count: 0,
    };

    if let Some(pool) = expr.pool {
        apply_pool_directives(&mut outcome, pool);
    }

    Ok(outcome)
}

fn apply_pool_directives(outcome: &mut RollOutcome, pool: PoolDirectives) {
    outcome.excluded_face = pool.exclude_face;
    if let Some(ex_val) = pool.exclude_face {
        for roll in &mut outcome.rolls {
            if roll.value == ex_val {
                roll.excluded = true;
                roll.kept = false;
                outcome.excluded_count += 1;
            }
        }
    }

    if let Some(k) = pool.keep_highest {
        let mut candidates: Vec<usize> = outcome
            .rolls
            .iter()
            .enumerate()
            .filter(|(_, r)| !r.excluded)
            .map(|(idx, _)| idx)
            .collect();
        for &idx in &candidates {
            outcome.rolls[idx].kept = false;
        }
        candidates.sort_by(|&a_idx, &b_idx| {
            let a = &outcome.rolls[a_idx];
            let b = &outcome.rolls[b_idx];
            b.value
                .cmp(&a.value)
                .then_with(|| {
                    if pool.compute_effect {
                        a.sides.cmp(&b.sides)
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
                .then_with(|| a_idx.cmp(&b_idx))
        });
        for idx in candidates.into_iter().take(k as usize) {
            outcome.rolls[idx].kept = true;
        }
    }

    outcome.total = outcome.modifier
        + outcome
            .rolls
            .iter()
            .filter(|r| r.kept && !r.excluded)
            .map(|r| r.sign * r.value)
            .sum::<i32>();

    if pool.compute_effect {
        outcome.effect_sides = Some(
            outcome
                .rolls
                .iter()
                .filter(|r| !r.excluded && !r.kept)
                .map(|r| r.sides)
                .max()
                .unwrap_or(4),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    #[test]
    fn rolls_standard_dice_with_modifier() {
        let mut rng = StdRng::seed_from_u64(42);
        let outcome = evaluate_with_rng("2d6+3", &mut rng).unwrap();
        assert_eq!(outcome.rolls.len(), 2);
        for r in &outcome.rolls {
            assert_eq!(r.sides, 6);
            assert!((1..=6).contains(&r.value));
            assert!(r.kept);
        }
        let sum: i32 = outcome.rolls.iter().map(|r| r.value).sum();
        assert_eq!(outcome.modifier, 3);
        assert_eq!(outcome.total, sum + 3);
    }

    #[test]
    fn evaluates_keep_highest_and_keep_lowest() {
        let mut rng = StdRng::seed_from_u64(7);
        let kh = evaluate_with_rng("2d20kh1+5", &mut rng).unwrap();
        assert_eq!(kh.rolls.len(), 2);
        assert_eq!(kh.rolls.iter().filter(|r| r.kept).count(), 1);
        let max_val = kh.rolls.iter().map(|r| r.value).max().unwrap();
        let kept_val = kh.rolls.iter().find(|r| r.kept).unwrap().value;
        assert_eq!(kept_val, max_val);
        assert_eq!(kh.total, max_val + 5);

        let kl = evaluate_with_rng("2d20kl1-2", &mut rng).unwrap();
        assert_eq!(kl.rolls.len(), 2);
        assert_eq!(kl.rolls.iter().filter(|r| r.kept).count(), 1);
        let min_val = kl.rolls.iter().map(|r| r.value).min().unwrap();
        let kept_low = kl.rolls.iter().find(|r| r.kept).unwrap().value;
        assert_eq!(kept_low, min_val);
        assert_eq!(kl.total, min_val - 2);
    }

    #[test]
    fn evaluates_cortex_heterogeneous_dice_pool() {
        let mut rng = StdRng::seed_from_u64(99);
        let pool = evaluate_with_rng("d8 + d10 + d6", &mut rng).unwrap();
        assert_eq!(pool.rolls.len(), 3);
        assert_eq!(pool.rolls[0].sides, 8);
        assert_eq!(pool.rolls[1].sides, 10);
        assert_eq!(pool.rolls[2].sides, 6);
        assert!((1..=8).contains(&pool.rolls[0].value));
        assert!((1..=10).contains(&pool.rolls[1].value));
        assert!((1..=6).contains(&pool.rolls[2].value));
        let sum: i32 = pool.rolls.iter().map(|r| r.value).sum();
        assert_eq!(pool.total, sum);
    }

    #[test]
    fn rejects_malformed_expressions() {
        assert!(matches!(
            parse_expression("   "),
            Err(DiceError::EmptyExpression)
        ));
        assert!(matches!(
            parse_expression("1d0"),
            Err(DiceError::InvalidBounds(_))
        ));
        assert!(matches!(
            parse_expression("2d6kh0"),
            Err(DiceError::InvalidBounds(_))
        ));
        assert!(matches!(
            parse_expression("2d6kh3"),
            Err(DiceError::InvalidBounds(_))
        ));
        assert!(matches!(
            parse_expression("2d6+"),
            Err(DiceError::InvalidSyntax(_))
        ));
        assert!(matches!(
            parse_expression("not_dice"),
            Err(DiceError::InvalidSyntax(_))
        ));
        assert!(matches!(
            parse_expression("pool(;keep=2)"),
            Err(DiceError::InvalidSyntax(_))
        ));
        assert!(matches!(
            parse_expression("pool(d8;keep=0)"),
            Err(DiceError::InvalidBounds(_))
        ));
    }

    #[test]
    fn evaluates_pool_keep_exclude_tiebreak_and_effect_die() {
        let mut outcome = RollOutcome {
            expression: String::from("pool(d8+d10+d6+d12;keep=2;exclude=1;effect)"),
            rolls: vec![
                DieRoll {
                    sides: 8,
                    value: 5,
                    kept: true,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 10,
                    value: 5,
                    kept: true,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 6,
                    value: 1,
                    kept: true,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 12,
                    value: 7,
                    kept: true,
                    excluded: false,
                    sign: 1,
                },
            ],
            modifier: 0,
            total: 0,
            effect_sides: None,
            excluded_face: None,
            excluded_count: 0,
        };
        apply_pool_directives(
            &mut outcome,
            PoolDirectives {
                keep_highest: Some(2),
                exclude_face: Some(1),
                compute_effect: true,
            },
        );
        // Keeps d12:7 and tied d8:5 (smaller die size kept so d10:5 remains Effect d10); d6:1 excluded.
        assert_eq!(outcome.total, 12);
        assert_eq!(outcome.effect_sides, Some(10));
        assert_eq!(outcome.excluded_count, 1);
        assert!(outcome.rolls[0].kept);
        assert!(!outcome.rolls[1].kept);
        assert!(outcome.rolls[2].excluded);
        assert!(outcome.rolls[3].kept);
        assert!(outcome.summary().contains("| Effect d10 | Excluded(1): 1"));

        // When all dice roll the excluded face, total is 0 and effect die falls back to d4.
        let mut all_excluded = RollOutcome {
            expression: String::from("pool(d8+d6;keep=2;exclude=1;effect)"),
            rolls: vec![
                DieRoll {
                    sides: 8,
                    value: 1,
                    kept: true,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 6,
                    value: 1,
                    kept: true,
                    excluded: false,
                    sign: 1,
                },
            ],
            modifier: 0,
            total: 0,
            effect_sides: None,
            excluded_face: None,
            excluded_count: 0,
        };
        apply_pool_directives(
            &mut all_excluded,
            PoolDirectives {
                keep_highest: Some(2),
                exclude_face: Some(1),
                compute_effect: true,
            },
        );
        assert_eq!(all_excluded.total, 0);
        assert_eq!(all_excluded.effect_sides, Some(4));
        assert_eq!(all_excluded.excluded_count, 2);

        // End-to-end random pool evaluation through evaluate_with_rng.
        let mut rng = StdRng::seed_from_u64(17);
        let rolled =
            evaluate_with_rng("pool(d8 + d10 + d6 + d8; keep=2; exclude=1; effect)", &mut rng)
                .unwrap();
        assert_eq!(rolled.rolls.len(), 4);
        assert!(rolled.effect_sides.is_some());
        assert!(rolled.rolls.iter().filter(|r| r.kept).count() <= 2);
        assert!(rolled.rolls.iter().all(|r| !(r.excluded && r.kept)));
    }
}
