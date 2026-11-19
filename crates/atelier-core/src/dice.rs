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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolDirectives {
    pub keep_highest: Option<u32>,
    pub exclude_face: Option<i32>,
    pub exclude_max: Option<i32>,
    pub effect_count: u32,
    pub target: Option<i32>,
    pub tie_wins: bool,
    pub margin_step: Option<i32>,
    pub extra_terms: Vec<Vec<Term>>,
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
    pub extra_rolls: Vec<DieRoll>,
    pub modifier: i32,
    pub total: i32,
    pub effect_sides: Option<u32>,
    pub effect_dice: Vec<u32>,
    pub effect_overflow: u32,
    pub all_excluded: bool,
    pub target: Option<i32>,
    pub beat_target: Option<bool>,
    pub margin_steps: u32,
    pub excluded_face: Option<i32>,
    pub excluded_max: Option<i32>,
    pub excluded_count: usize,
}

fn is_excluded_face(value: i32, exclude_face: Option<i32>, exclude_max: Option<i32>) -> bool {
    exclude_face == Some(value) || exclude_max.is_some_and(|max_face| value <= max_face)
}

fn format_die_roll(r: &DieRoll) -> String {
    let prefix = if r.sign < 0 { "-" } else { "" };
    if r.excluded {
        format!("!{prefix}d{}:{}!", r.sides, r.value)
    } else if r.kept {
        format!("{prefix}d{}:{}", r.sides, r.value)
    } else {
        format!("~{prefix}d{}:{}~", r.sides, r.value)
    }
}

impl RollOutcome {
    pub fn summary(&self) -> String {
        let dice_parts: Vec<String> = self.rolls.iter().map(format_die_roll).collect();
        let extra_part = if self.extra_rolls.is_empty() {
            String::new()
        } else {
            let parts: Vec<String> = self.extra_rolls.iter().map(format_die_roll).collect();
            format!(" + extra[{}]", parts.join(", "))
        };

        let mod_part = if self.modifier > 0 {
            format!(" + {}", self.modifier)
        } else if self.modifier < 0 {
            format!(" - {}", self.modifier.abs())
        } else {
            String::new()
        };

        let mut out = format!(
            "{} => [{}]{}{} = {}",
            self.expression,
            dice_parts.join(", "),
            extra_part,
            mod_part,
            self.total
        );
        if let Some(t) = self.target {
            if self.all_excluded || self.beat_target == Some(false) {
                out.push_str(&format!(" (vs {t}: Fail)"));
            } else if self.margin_steps > 0 {
                let margin = self.total - t;
                out.push_str(&format!(
                    " (vs {t}: +{margin}, +{} step)",
                    self.margin_steps
                ));
            } else {
                out.push_str(&format!(" (vs {t}: Pass)"));
            }
        }
        if self.all_excluded {
            out.push_str(" | All Excluded");
        } else if !self.effect_dice.is_empty() {
            let eff_parts: Vec<String> = self
                .effect_dice
                .iter()
                .enumerate()
                .map(|(idx, s)| {
                    if idx == 0 && self.effect_overflow > 0 {
                        format!("d{s}+")
                    } else {
                        format!("d{s}")
                    }
                })
                .collect();
            out.push_str(&format!(" | Effect {}", eff_parts.join(", ")));
        }
        if self.excluded_count > 0 {
            if let Some(max_f) = self.excluded_max {
                out.push_str(&format!(" | Excluded(<={max_f}): {}", self.excluded_count));
            } else if let Some(face) = self.excluded_face {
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
        exclude_max: None,
        effect_count: 0,
        target: None,
        tie_wins: false,
        margin_step: None,
        extra_terms: Vec::new(),
    };

    for dir in parts {
        if dir.is_empty() {
            return Err(DiceError::InvalidSyntax(compact.to_string()));
        }
        let lower = dir.to_ascii_lowercase();
        if let Some(val) = lower.strip_prefix("keep=") {
            if val == "all" {
                pool.keep_highest = None;
            } else {
                let k: u32 = val
                    .parse()
                    .map_err(|_| DiceError::InvalidSyntax(dir.to_string()))?;
                if k == 0 {
                    return Err(DiceError::InvalidBounds(dir.to_string()));
                }
                pool.keep_highest = Some(k);
            }
        } else if let Some(val) = lower.strip_prefix("exclude=") {
            let face: i32 = val
                .parse()
                .map_err(|_| DiceError::InvalidSyntax(dir.to_string()))?;
            if face <= 0 {
                return Err(DiceError::InvalidBounds(dir.to_string()));
            }
            pool.exclude_face = Some(face);
        } else if let Some(val) = lower.strip_prefix("exclude_max=") {
            let max_face: i32 = val
                .parse()
                .map_err(|_| DiceError::InvalidSyntax(dir.to_string()))?;
            if max_face <= 0 {
                return Err(DiceError::InvalidBounds(dir.to_string()));
            }
            pool.exclude_max = Some(max_face);
        } else if lower == "effect" {
            pool.effect_count = 1;
        } else if let Some(val) = lower.strip_prefix("effect=") {
            let count: u32 = val
                .parse()
                .map_err(|_| DiceError::InvalidSyntax(dir.to_string()))?;
            if count == 0 || count > 10 {
                return Err(DiceError::InvalidBounds(dir.to_string()));
            }
            pool.effect_count = count;
        } else if let Some(val) = lower.strip_prefix("target=") {
            let t: i32 = val
                .parse()
                .map_err(|_| DiceError::InvalidSyntax(dir.to_string()))?;
            if t <= 0 {
                return Err(DiceError::InvalidBounds(dir.to_string()));
            }
            pool.target = Some(t);
        } else if lower == "tie_wins" {
            pool.tie_wins = true;
        } else if let Some(val) = lower.strip_prefix("margin_step=") {
            let step: i32 = val
                .parse()
                .map_err(|_| DiceError::InvalidSyntax(dir.to_string()))?;
            if step <= 0 {
                return Err(DiceError::InvalidBounds(dir.to_string()));
            }
            pool.margin_step = Some(step);
        } else if let Some(val) = lower.strip_prefix("extra=") {
            if val.is_empty() {
                return Err(DiceError::InvalidSyntax(dir.to_string()));
            }
            let extra = parse_plain_terms(val)?;
            if extra.is_empty() {
                return Err(DiceError::InvalidSyntax(dir.to_string()));
            }
            pool.extra_terms.push(extra);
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

const DIE_LADDER: [u32; 5] = [4, 6, 8, 10, 12];

fn roll_dice_term<R: Rng + ?Sized>(
    sign: i32,
    count: u32,
    sides: u32,
    keep: KeepSelector,
    exclude_face: Option<i32>,
    exclude_max: Option<i32>,
    rng: &mut R,
) -> Vec<DieRoll> {
    let mut rolls: Vec<DieRoll> = (0..count as usize)
        .map(|_| {
            let value = rng.gen_range(1..=sides as i32);
            DieRoll {
                sides,
                value,
                kept: false,
                excluded: is_excluded_face(value, exclude_face, exclude_max),
                sign,
            }
        })
        .collect();

    let mut eligible: Vec<usize> = rolls
        .iter()
        .enumerate()
        .filter(|(_, r)| !r.excluded)
        .map(|(idx, _)| idx)
        .collect();

    match keep {
        KeepSelector::All => {
            for idx in eligible {
                rolls[idx].kept = true;
            }
        }
        KeepSelector::Highest(k) => {
            eligible.sort_by(|&a, &b| rolls[b].value.cmp(&rolls[a].value).then_with(|| a.cmp(&b)));
            for idx in eligible.into_iter().take(k as usize) {
                rolls[idx].kept = true;
            }
        }
        KeepSelector::Lowest(k) => {
            eligible.sort_by(|&a, &b| rolls[a].value.cmp(&rolls[b].value).then_with(|| a.cmp(&b)));
            for idx in eligible.into_iter().take(k as usize) {
                rolls[idx].kept = true;
            }
        }
    }

    rolls
}

fn step_up_die(sides: u32, steps: u32) -> (u32, u32) {
    let base_idx = DIE_LADDER
        .iter()
        .position(|&s| s >= sides)
        .unwrap_or(DIE_LADDER.len() - 1);
    let target_idx = base_idx + steps as usize;
    if target_idx < DIE_LADDER.len() {
        (DIE_LADDER[target_idx], 0)
    } else {
        (
            *DIE_LADDER.last().unwrap(),
            (target_idx - (DIE_LADDER.len() - 1)) as u32,
        )
    }
}

pub fn evaluate_with_rng<R: Rng + ?Sized>(
    input: &str,
    rng: &mut R,
) -> Result<RollOutcome, DiceError> {
    let expr = parse_expression(input)?;
    let mut all_rolls = Vec::new();
    let mut extra_rolls = Vec::new();
    let mut modifier = 0i32;
    let mut total = 0i32;

    for term in &expr.terms {
        match *term {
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
                let rolled = roll_dice_term(sign, count, sides, keep, None, None, rng);
                if expr.pool.is_none() {
                    total += rolled
                        .iter()
                        .filter(|r| r.kept)
                        .map(|r| r.sign * r.value)
                        .sum::<i32>();
                }
                all_rolls.extend(rolled);
            }
        }
    }

    if let Some(pool) = &expr.pool {
        for extra_term_group in &pool.extra_terms {
            for term in extra_term_group {
                match *term {
                    Term::Constant(c) => modifier += c,
                    Term::Dice {
                        sign,
                        count,
                        sides,
                        keep,
                    } => {
                        let rolled = roll_dice_term(
                            sign,
                            count,
                            sides,
                            keep,
                            pool.exclude_face,
                            pool.exclude_max,
                            rng,
                        );
                        extra_rolls.extend(rolled);
                    }
                }
            }
        }
    }

    let mut outcome = RollOutcome {
        expression: expr.raw,
        rolls: all_rolls,
        extra_rolls,
        modifier,
        total,
        effect_sides: None,
        effect_dice: Vec::new(),
        effect_overflow: 0,
        all_excluded: false,
        target: None,
        beat_target: None,
        margin_steps: 0,
        excluded_face: None,
        excluded_max: None,
        excluded_count: 0,
    };

    if let Some(pool) = &expr.pool {
        apply_pool_directives(&mut outcome, pool);
    }

    Ok(outcome)
}

fn apply_pool_directives(outcome: &mut RollOutcome, pool: &PoolDirectives) {
    outcome.excluded_face = pool.exclude_face;
    outcome.excluded_max = pool.exclude_max;
    outcome.all_excluded = false;
    outcome.effect_dice.clear();
    outcome.effect_overflow = 0;
    outcome.effect_sides = None;
    outcome.target = pool.target;
    outcome.beat_target = None;
    outcome.margin_steps = 0;

    if pool.exclude_face.is_some() || pool.exclude_max.is_some() {
        for roll in &mut outcome.rolls {
            if is_excluded_face(roll.value, pool.exclude_face, pool.exclude_max) {
                roll.excluded = true;
                roll.kept = false;
            }
        }
    }
    outcome.excluded_count = outcome.rolls.iter().filter(|r| r.excluded).count()
        + outcome.extra_rolls.iter().filter(|r| r.excluded).count();

    if (pool.exclude_face.is_some() || pool.exclude_max.is_some())
        && !outcome.rolls.is_empty()
        && outcome.rolls.iter().all(|r| r.excluded)
    {
        outcome.all_excluded = true;
        outcome.total = 0;
        if pool.target.is_some() {
            outcome.beat_target = Some(false);
        }
        return;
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
                    if pool.effect_count > 0 {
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

    let kept_main: i32 = outcome
        .rolls
        .iter()
        .filter(|r| r.kept && !r.excluded)
        .map(|r| r.sign * r.value)
        .sum();
    let kept_extra: i32 = outcome
        .extra_rolls
        .iter()
        .filter(|r| r.kept && !r.excluded)
        .map(|r| r.sign * r.value)
        .sum();
    outcome.total = outcome.modifier + kept_main + kept_extra;

    if pool.effect_count > 0 {
        let mut unkept_sides: Vec<u32> = outcome
            .rolls
            .iter()
            .filter(|r| !r.excluded && !r.kept)
            .map(|r| r.sides)
            .collect();
        unkept_sides.sort_by(|a, b| b.cmp(a));
        let mut effects: Vec<u32> = unkept_sides
            .into_iter()
            .take(pool.effect_count as usize)
            .collect();
        while effects.len() < pool.effect_count as usize {
            effects.push(4);
        }
        outcome.effect_dice = effects;
    }

    if let Some(t) = pool.target {
        let won = if pool.tie_wins {
            outcome.total >= t
        } else {
            outcome.total > t
        };
        outcome.beat_target = Some(won);
        if won {
            if let Some(step) = pool.margin_step {
                let steps = ((outcome.total - t) / step).max(0) as u32;
                outcome.margin_steps = steps;
                if steps > 0 && !outcome.effect_dice.is_empty() {
                    let (new_sides, overflow) = step_up_die(outcome.effect_dice[0], steps);
                    outcome.effect_dice[0] = new_sides;
                    outcome.effect_overflow = overflow;
                }
            }
        }
    }

    outcome.effect_sides = outcome.effect_dice.first().copied();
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
        let make_outcome = |expr: &str, rolls: Vec<DieRoll>| RollOutcome {
            expression: String::from(expr),
            rolls,
            extra_rolls: Vec::new(),
            modifier: 0,
            total: 0,
            effect_sides: None,
            effect_dice: Vec::new(),
            effect_overflow: 0,
            all_excluded: false,
            target: None,
            beat_target: None,
            margin_steps: 0,
            excluded_face: None,
            excluded_max: None,
            excluded_count: 0,
        };

        let mut outcome = make_outcome(
            "pool(d8+d10+d6+d12;keep=2;exclude=1;effect)",
            vec![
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
        );
        apply_pool_directives(
            &mut outcome,
            &PoolDirectives {
                keep_highest: Some(2),
                exclude_face: Some(1),
                exclude_max: None,
                effect_count: 1,
                target: None,
                tie_wins: false,
                margin_step: None,
                extra_terms: Vec::new(),
            },
        );
        // Keeps d12:7 and tied d8:5 (smaller die size kept so d10:5 remains Effect d10); d6:1 excluded.
        assert_eq!(outcome.total, 12);
        assert_eq!(outcome.effect_sides, Some(10));
        assert_eq!(outcome.effect_dice, vec![10]);
        assert_eq!(outcome.excluded_count, 1);
        assert!(!outcome.all_excluded);
        assert!(outcome.rolls[0].kept);
        assert!(!outcome.rolls[1].kept);
        assert!(outcome.rolls[2].excluded);
        assert!(outcome.rolls[3].kept);
        assert!(outcome.summary().contains("| Effect d10 | Excluded(1): 1"));

        // When no unkept non-excluded dice remain, effect die falls back to d4.
        let mut no_leftover = make_outcome(
            "pool(d8+d6;keep=2;exclude=1;effect)",
            vec![
                DieRoll {
                    sides: 8,
                    value: 6,
                    kept: true,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 6,
                    value: 4,
                    kept: true,
                    excluded: false,
                    sign: 1,
                },
            ],
        );
        apply_pool_directives(
            &mut no_leftover,
            &PoolDirectives {
                keep_highest: Some(2),
                exclude_face: Some(1),
                exclude_max: None,
                effect_count: 1,
                target: None,
                tie_wins: false,
                margin_step: None,
                extra_terms: Vec::new(),
            },
        );
        assert_eq!(no_leftover.total, 10);
        assert_eq!(no_leftover.effect_sides, Some(4));
        assert!(!no_leftover.all_excluded);

        // When all dice roll the excluded face, total is 0 and no effect die is returned.
        let mut all_excluded = make_outcome(
            "pool(d8+d6;keep=2;exclude=1;effect)",
            vec![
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
        );
        apply_pool_directives(
            &mut all_excluded,
            &PoolDirectives {
                keep_highest: Some(2),
                exclude_face: Some(1),
                exclude_max: None,
                effect_count: 1,
                target: Some(7),
                tie_wins: false,
                margin_step: Some(5),
                extra_terms: Vec::new(),
            },
        );
        assert!(all_excluded.all_excluded);
        assert_eq!(all_excluded.total, 0);
        assert_eq!(all_excluded.effect_sides, None);
        assert!(all_excluded.effect_dice.is_empty());
        assert_eq!(all_excluded.beat_target, Some(false));
        assert_eq!(all_excluded.excluded_count, 2);
        assert!(all_excluded.summary().contains("(vs 7: Fail)"));
        assert!(all_excluded.summary().contains("| All Excluded"));

        // End-to-end random pool evaluation through evaluate_with_rng.
        let mut rng = StdRng::seed_from_u64(17);
        let rolled =
            evaluate_with_rng("pool(d8 + d10 + d6 + d8; keep=2; exclude=1; effect)", &mut rng)
                .unwrap();
        assert_eq!(rolled.rolls.len(), 4);
        assert!(rolled.rolls.iter().filter(|r| r.kept).count() <= 2);
        assert!(rolled.rolls.iter().all(|r| !(r.excluded && r.kept)));
    }

    #[test]
    fn evaluates_pool_multi_effect_keep_all_extra_and_targets() {
        let mut outcome = RollOutcome {
            expression: String::from(
                "pool(d12+d10+d8+d6;keep=2;exclude=1;effect=2;target=10;margin_step=5)",
            ),
            rolls: vec![
                DieRoll {
                    sides: 12,
                    value: 9,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 10,
                    value: 8,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 8,
                    value: 3,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 6,
                    value: 2,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
            ],
            extra_rolls: Vec::new(),
            modifier: 0,
            total: 0,
            effect_sides: None,
            effect_dice: Vec::new(),
            effect_overflow: 0,
            all_excluded: false,
            target: None,
            beat_target: None,
            margin_steps: 0,
            excluded_face: None,
            excluded_max: None,
            excluded_count: 0,
        };
        let parsed = parse_expression(
            "pool(d12+d10+d8+d6;keep=2;exclude=1;effect=2;target=10;margin_step=5)",
        )
        .unwrap();
        apply_pool_directives(&mut outcome, parsed.pool.as_ref().unwrap());
        // Total = 9 + 8 = 17 vs 10 (+7 -> +1 step); unkept [d8, d6], primary steps d8->d10.
        assert_eq!(outcome.total, 17);
        assert_eq!(outcome.beat_target, Some(true));
        assert_eq!(outcome.margin_steps, 1);
        assert_eq!(outcome.effect_dice, vec![10, 6]);
        assert_eq!(outcome.effect_overflow, 0);
        assert!(outcome
            .summary()
            .contains("(vs 10: +7, +1 step) | Effect d10, d6"));

        // Padding missing second effect die to d4 and stepping d10 past d12 into overflow.
        let mut overflow = RollOutcome {
            expression: String::from(
                "pool(d12+d12+d10;keep=2;exclude=1;effect=2;target=10;margin_step=5)",
            ),
            rolls: vec![
                DieRoll {
                    sides: 12,
                    value: 11,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 12,
                    value: 10,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 10,
                    value: 4,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
            ],
            extra_rolls: Vec::new(),
            modifier: 0,
            total: 0,
            effect_sides: None,
            effect_dice: Vec::new(),
            effect_overflow: 0,
            all_excluded: false,
            target: None,
            beat_target: None,
            margin_steps: 0,
            excluded_face: None,
            excluded_max: None,
            excluded_count: 0,
        };
        let parsed_ov = parse_expression(
            "pool(d12+d12+d10;keep=2;exclude=1;effect=2;target=10;margin_step=5)",
        )
        .unwrap();
        apply_pool_directives(&mut overflow, parsed_ov.pool.as_ref().unwrap());
        // Total 21 vs 10 -> +2 steps: d10 -> d12 with overflow 1, second effect padded to d4.
        assert_eq!(overflow.margin_steps, 2);
        assert_eq!(overflow.effect_dice, vec![12, 4]);
        assert_eq!(overflow.effect_overflow, 1);
        assert!(overflow.summary().contains("| Effect d12+, d4"));

        // Strict target misses ties unless tie_wins is enabled.
        let mut tie = RollOutcome {
            expression: String::from("pool(d8+d6;keep=2;target=9)"),
            rolls: vec![
                DieRoll {
                    sides: 8,
                    value: 5,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 6,
                    value: 4,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
            ],
            extra_rolls: Vec::new(),
            modifier: 0,
            total: 0,
            effect_sides: None,
            effect_dice: Vec::new(),
            effect_overflow: 0,
            all_excluded: false,
            target: None,
            beat_target: None,
            margin_steps: 0,
            excluded_face: None,
            excluded_max: None,
            excluded_count: 0,
        };
        let p_strict = parse_expression("pool(d8+d6;keep=2;target=9)").unwrap();
        apply_pool_directives(&mut tie, p_strict.pool.as_ref().unwrap());
        assert_eq!(tie.beat_target, Some(false));
        assert!(tie.summary().contains("(vs 9: Fail)"));

        let p_tie_wins = parse_expression("pool(d8+d6;keep=2;target=9;tie_wins)").unwrap();
        apply_pool_directives(&mut tie, p_tie_wins.pool.as_ref().unwrap());
        assert_eq!(tie.beat_target, Some(true));
        assert!(tie.summary().contains("(vs 9: Pass)"));

        // keep=all + extra term (extra rolls respect exclude=1 and keep highest).
        let mut rng = StdRng::seed_from_u64(123);
        let extra_res = evaluate_with_rng(
            "pool(d8+d6+d4;keep=all;exclude=1;extra=2d6kh1;extra=1d8)",
            &mut rng,
        )
        .unwrap();
        assert_eq!(extra_res.rolls.len(), 3);
        assert_eq!(extra_res.extra_rolls.len(), 3);
        let kept_extra_count = extra_res.extra_rolls.iter().filter(|r| r.kept).count();
        assert!(kept_extra_count <= 2);
        assert!(extra_res
            .extra_rolls
            .iter()
            .all(|r| !(r.excluded && r.kept)));
        let expected_total = extra_res
            .rolls
            .iter()
            .filter(|r| r.kept && !r.excluded)
            .map(|r| r.value)
            .sum::<i32>()
            + extra_res
                .extra_rolls
                .iter()
                .filter(|r| r.kept && !r.excluded)
                .map(|r| r.value)
                .sum::<i32>();
        if !extra_res.all_excluded {
            assert_eq!(extra_res.total, expected_total);
        }
        assert!(extra_res.summary().contains(" + extra["));

        assert!(matches!(
            parse_expression("pool(d8;effect=0)"),
            Err(DiceError::InvalidBounds(_))
        ));
        assert!(matches!(
            parse_expression("pool(d8;extra=)"),
            Err(DiceError::InvalidSyntax(_))
        ));
    }

    #[test]
    fn evaluates_pool_exclude_max_threshold() {
        assert!(matches!(
            parse_expression("pool(d8;exclude_max=0)"),
            Err(DiceError::InvalidBounds(_))
        ));

        let mut outcome = RollOutcome {
            expression: String::from("pool(d12+d10+d8+d6;keep=2;exclude_max=2;effect)"),
            rolls: vec![
                DieRoll {
                    sides: 12,
                    value: 2,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 10,
                    value: 1,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 8,
                    value: 7,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 6,
                    value: 5,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
            ],
            extra_rolls: Vec::new(),
            modifier: 0,
            total: 0,
            effect_sides: None,
            effect_dice: Vec::new(),
            effect_overflow: 0,
            all_excluded: false,
            target: None,
            beat_target: None,
            margin_steps: 0,
            excluded_face: None,
            excluded_max: None,
            excluded_count: 0,
        };
        let parsed =
            parse_expression("pool(d12+d10+d8+d6;keep=2;exclude_max=2;effect)").unwrap();
        apply_pool_directives(&mut outcome, parsed.pool.as_ref().unwrap());
        assert_eq!(outcome.excluded_count, 2);
        assert!(!outcome.all_excluded);
        assert_eq!(outcome.total, 12);
        assert_eq!(outcome.effect_dice, vec![4]);
        assert!(outcome.summary().contains("| Effect d4 | Excluded(<=2): 2"));

        // When every main die rolls <= 2, pool fails with all_excluded.
        let mut botch = RollOutcome {
            expression: String::from("pool(d8+d6;keep=2;exclude_max=2;effect;target=7)"),
            rolls: vec![
                DieRoll {
                    sides: 8,
                    value: 2,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
                DieRoll {
                    sides: 6,
                    value: 1,
                    kept: false,
                    excluded: false,
                    sign: 1,
                },
            ],
            extra_rolls: Vec::new(),
            modifier: 0,
            total: 99,
            effect_sides: Some(6),
            effect_dice: vec![6],
            effect_overflow: 0,
            all_excluded: false,
            target: None,
            beat_target: None,
            margin_steps: 0,
            excluded_face: None,
            excluded_max: None,
            excluded_count: 0,
        };
        let parsed_botch =
            parse_expression("pool(d8+d6;keep=2;exclude_max=2;effect;target=7)").unwrap();
        apply_pool_directives(&mut botch, parsed_botch.pool.as_ref().unwrap());
        assert!(botch.all_excluded);
        assert_eq!(botch.total, 0);
        assert!(botch.effect_dice.is_empty());
        assert_eq!(botch.beat_target, Some(false));
        assert!(botch
            .summary()
            .contains("(vs 7: Fail) | All Excluded | Excluded(<=2): 2"));
    }
}
