use rand::Rng;
use std::collections::VecDeque;
use thiserror::Error;

const MAX_REROLLS_PER_DIE: usize = 100;
const MAX_EXPLOSIONS_PER_TERM: usize = 100;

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
pub enum ValueSelector {
    Eq(i32),
    Lt(i32),
    Gt(i32),
    Le(i32),
    Ge(i32),
}

impl ValueSelector {
    fn matches(self, value: i32) -> bool {
        match self {
            Self::Eq(n) => value == n,
            Self::Lt(n) => value < n,
            Self::Gt(n) => value > n,
            Self::Le(n) => value <= n,
            Self::Ge(n) => value >= n,
        }
    }

    fn matches_all_faces(self, sides: u32) -> bool {
        (1..=sides as i32).all(|v| self.matches(v))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiceMod {
    KeepHighest(u32),
    KeepLowest(u32),
    DropHighest(u32),
    DropLowest(u32),
    KeepSelector(ValueSelector),
    DropSelector(ValueSelector),
    RerollOnce(ValueSelector),
    RerollRecursive(ValueSelector),
    ExplodeRecursive(Option<ValueSelector>),
    ExplodeOnce(Option<ValueSelector>),
    MinValue(i32),
    MaxValue(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Plus,
    Minus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprNode {
    Number(i32),
    Dice {
        count: u32,
        sides: u32,
        mods: Vec<DiceMod>,
    },
    Unary {
        op: UnaryOp,
        expr: Box<ExprNode>,
    },
    Binary {
        op: BinOp,
        left: Box<ExprNode>,
        right: Box<ExprNode>,
    },
}

impl ExprNode {
    fn contains_dice(&self) -> bool {
        match self {
            Self::Number(_) => false,
            Self::Dice { .. } => true,
            Self::Unary { expr, .. } => expr.contains_dice(),
            Self::Binary { left, right, .. } => left.contains_dice() || right.contains_dice(),
        }
    }

    fn is_additive_dice_compatible(&self) -> bool {
        match self {
            Self::Number(_) | Self::Dice { .. } => true,
            Self::Unary { expr, .. } => expr.is_additive_dice_compatible(),
            Self::Binary { op, left, right } => match op {
                BinOp::Add | BinOp::Sub => {
                    left.is_additive_dice_compatible() && right.is_additive_dice_compatible()
                }
                BinOp::Mul | BinOp::Div | BinOp::FloorDiv | BinOp::Mod => {
                    !left.contains_dice() && !right.contains_dice()
                }
            },
        }
    }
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
    pub degree_step: Option<i32>,
    pub nat_shift: bool,
    pub extra_terms: Vec<ExprNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiceExpression {
    pub raw: String,
    pub root: ExprNode,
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
    pub degree_step: Option<i32>,
    pub nat_shift: bool,
    pub degree: Option<i8>,
    pub excluded_face: Option<i32>,
    pub excluded_max: Option<i32>,
    pub excluded_count: usize,
}

fn evaluate_degree(
    total: i32,
    target: i32,
    tie_wins: bool,
    step: i32,
    nat_shift: bool,
    rolls: &[DieRoll],
) -> i8 {
    let diff = total - target;
    let mut tier: i8 = if tie_wins {
        if diff >= step {
            2
        } else if diff >= 0 {
            1
        } else if diff <= -step {
            -2
        } else {
            -1
        }
    } else if diff > step {
        2
    } else if diff > 0 {
        1
    } else if diff < -step {
        -2
    } else {
        -1
    };

    if nat_shift {
        let kept_pos: Vec<&DieRoll> = rolls
            .iter()
            .filter(|r| r.kept && !r.excluded && r.sign > 0)
            .collect();
        if kept_pos.len() == 1 {
            let die = kept_pos[0];
            if die.sides > 1 && die.value == die.sides as i32 {
                tier = match tier {
                    -2 => -1,
                    -1 => 1,
                    _ => 2,
                };
            } else if die.sides > 1 && die.value == 1 {
                tier = match tier {
                    2 => 1,
                    1 => -1,
                    _ => -2,
                };
            }
        }
    }
    tier
}

fn degree_label(deg: i8) -> &'static str {
    match deg {
        2 => "Crit Pass",
        1 => "Pass",
        -2 => "Crit Fail",
        _ => "Fail",
    }
}

fn is_excluded_face(value: i32, exclude_face: Option<i32>, exclude_max: Option<i32>) -> bool {
    exclude_face == Some(value) || exclude_max.is_some_and(|max_face| value <= max_face)
}

fn format_die_value(r: &DieRoll) -> String {
    let prefix = if r.sign < 0 { "-" } else { "" };
    format!("{prefix}d{}:{}", r.sides, r.value)
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedRollSummary {
    pub header: Option<String>,
    pub headline_total: String,
    pub target_result: Option<String>,
    pub is_pass: bool,
    pub is_fail: bool,
    pub effect: Option<String>,
    pub kept_dice: Vec<String>,
    pub unkept_dice: Vec<String>,
    pub excluded_dice: Vec<String>,
    pub extra_kept: Vec<String>,
    pub extra_other: Vec<String>,
    pub modifier: Option<String>,
    pub excluded_note: Option<String>,
    pub expression: Option<String>,
}

impl RollOutcome {
    pub fn summary(&self) -> String {
        self.summary_with_target(None)
    }

    pub fn summary_with_target(&self, fallback_target: Option<i32>) -> String {
        let mut headline = if self.all_excluded {
            String::from("All Excluded")
        } else {
            self.total.to_string()
        };
        if let Some(t) = self.target {
            if self.all_excluded {
                headline.push_str(&format!(" (vs {t}: Fail)"));
            } else if let Some(deg) = self.degree {
                let diff = self.total - t;
                let label = degree_label(deg);
                headline.push_str(&format!(" (vs {t}: {label} ({diff:+}))"));
            } else if self.beat_target == Some(false) {
                headline.push_str(&format!(" (vs {t}: Fail)"));
            } else if self.margin_steps > 0 {
                let margin = self.total - t;
                headline.push_str(&format!(" (vs {t}: +{margin}, +{} step)", self.margin_steps));
            } else {
                headline.push_str(&format!(" (vs {t}: Pass)"));
            }
        } else if let Some(t) = fallback_target {
            let diff = self.total - t;
            if self.all_excluded {
                headline.push_str(&format!(" (vs {t}: Fail ({diff:+}))"));
            } else if let Some(step) = self.degree_step {
                let deg = evaluate_degree(self.total, t, true, step, self.nat_shift, &self.rolls);
                let label = degree_label(deg);
                headline.push_str(&format!(" (vs {t}: {label} ({diff:+}))"));
            } else if self.total < t {
                headline.push_str(&format!(" (vs {t}: Fail ({diff:+}))"));
            } else {
                headline.push_str(&format!(" (vs {t}: Pass ({diff:+}))"));
            }
        }

        let mut parts = vec![headline];

        if !self.all_excluded && !self.effect_dice.is_empty() {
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
            parts.push(format!("Effect {}", eff_parts.join(", ")));
        }

        let kept_main: Vec<String> = self
            .rolls
            .iter()
            .filter(|r| !r.excluded && r.kept)
            .map(format_die_value)
            .collect();
        let unkept_main: Vec<String> = self
            .rolls
            .iter()
            .filter(|r| !r.excluded && !r.kept)
            .map(format_die_value)
            .collect();
        let excluded_all: Vec<String> = self
            .rolls
            .iter()
            .chain(self.extra_rolls.iter())
            .filter(|r| r.excluded)
            .map(format_die_value)
            .collect();

        if !kept_main.is_empty() {
            let dice_label =
                if unkept_main.is_empty() && excluded_all.is_empty() && self.extra_rolls.is_empty() {
                    "Dice"
                } else {
                    "Kept"
                };
            parts.push(format!("{dice_label}: {}", kept_main.join(", ")));
        }

        if !self.extra_rolls.is_empty() {
            let extra_kept: Vec<String> = self
                .extra_rolls
                .iter()
                .filter(|r| !r.excluded && r.kept)
                .map(format_die_value)
                .collect();
            let extra_unkept: Vec<String> = self
                .extra_rolls
                .iter()
                .filter(|r| !r.excluded && !r.kept)
                .map(format_die_value)
                .collect();
            if !extra_kept.is_empty() {
                parts.push(format!("Extra: {}", extra_kept.join(", ")));
            }
            if !extra_unkept.is_empty() {
                parts.push(format!("Extra Unkept: {}", extra_unkept.join(", ")));
            }
        }

        if self.modifier != 0 {
            parts.push(format!("Mod: {:+}", self.modifier));
        }

        if !unkept_main.is_empty() {
            parts.push(format!("Unkept: {}", unkept_main.join(", ")));
        }

        if self.excluded_count > 0 {
            let label = if let Some(max_f) = self.excluded_max {
                format!("Excluded(<={max_f}): {}", self.excluded_count)
            } else if let Some(face) = self.excluded_face {
                format!("Excluded({face}): {}", self.excluded_count)
            } else {
                format!("Excluded: {}", self.excluded_count)
            };
            if excluded_all.is_empty() {
                parts.push(label);
            } else {
                parts.push(format!("{label} [{}]", excluded_all.join(", ")));
            }
        }

        if !self.expression.trim().is_empty() {
            parts.push(format!("Expr: {}", self.expression.trim()));
        }

        parts.join(" | ")
    }
}

fn split_csv_items(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

pub fn parse_roll_log_content(content: &str) -> Option<ParsedRollSummary> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return None;
    }

    let (header, rest) = if let Some(after_open) = trimmed.strip_prefix('[') {
        if let Some((hdr, body)) = after_open.split_once("] ") {
            (Some(hdr.trim().to_string()), body.trim())
        } else {
            (None, trimmed)
        }
    } else {
        (None, trimmed)
    };

    if rest.starts_with("Static Target ") {
        return Some(ParsedRollSummary {
            header,
            headline_total: rest.to_string(),
            ..Default::default()
        });
    }

    if rest.contains(" => [")
        && !rest.contains(" | Kept: ")
        && !rest.contains(" | Dice: ")
        && !rest.contains(" | Expr: ")
    {
        return parse_legacy_roll_summary(header, rest);
    }

    let mut segments = rest.split(" | ");
    let head = segments.next()?.trim();
    let (headline_total, target_result) = if let Some((tot, tgt)) = head.split_once(" (") {
        if let Some(inner) = tgt.strip_suffix(')') {
            (tot.trim().to_string(), Some(inner.trim().to_string()))
        } else {
            (head.to_string(), None)
        }
    } else {
        (head.to_string(), None)
    };

    if headline_total != "All Excluded" && headline_total.parse::<i32>().is_err() {
        return None;
    }

    let mut parsed = ParsedRollSummary {
        header,
        headline_total,
        target_result,
        ..Default::default()
    };

    for seg in segments {
        let seg = seg.trim();
        if seg.starts_with("Effect ") {
            parsed.effect = Some(seg.to_string());
        } else if let Some(v) = seg
            .strip_prefix("Dice: ")
            .or_else(|| seg.strip_prefix("Kept: "))
        {
            parsed.kept_dice = split_csv_items(v);
        } else if let Some(v) = seg.strip_prefix("Extra: ") {
            parsed.extra_kept = split_csv_items(v);
        } else if let Some(v) = seg.strip_prefix("Extra Unkept: ") {
            parsed.extra_other = split_csv_items(v);
        } else if let Some(v) = seg.strip_prefix("Unkept: ") {
            parsed.unkept_dice = split_csv_items(v);
        } else if let Some(v) = seg.strip_prefix("Mod: ") {
            parsed.modifier = Some(v.trim().to_string());
        } else if seg.starts_with("Excluded") {
            if let Some((note, dice_part)) = seg.split_once(" [") {
                parsed.excluded_note = Some(note.trim().to_string());
                if let Some(inner) = dice_part.strip_suffix(']') {
                    parsed.excluded_dice = split_csv_items(inner);
                }
            } else {
                parsed.excluded_note = Some(seg.to_string());
            }
        } else if let Some(v) = seg.strip_prefix("Expr: ") {
            parsed.expression = Some(v.trim().to_string());
        }
    }

    finalize_verdict_flags(&mut parsed);
    Some(parsed)
}

fn parse_legacy_roll_summary(header: Option<String>, rest: &str) -> Option<ParsedRollSummary> {
    let (expr, rhs) = rest.split_once(" => [")?;
    let (dice_raw, after_dice) = rhs.split_once(']')?;

    let mut parsed = ParsedRollSummary {
        header,
        expression: Some(expr.trim().to_string()),
        ..Default::default()
    };

    for token in split_csv_items(dice_raw) {
        if let Some(inner) = token.strip_prefix('!').and_then(|s| s.strip_suffix('!')) {
            parsed.excluded_dice.push(inner.to_string());
        } else if let Some(inner) = token.strip_prefix('~').and_then(|s| s.strip_suffix('~')) {
            parsed.unkept_dice.push(inner.to_string());
        } else {
            parsed.kept_dice.push(token);
        }
    }

    let mut tail = after_dice.trim();
    if let Some(after_extra) = tail.strip_prefix("+ extra[") {
        if let Some((extra_raw, rem)) = after_extra.split_once(']') {
            for token in split_csv_items(extra_raw) {
                if let Some(inner) = token.strip_prefix('!').and_then(|s| s.strip_suffix('!')) {
                    parsed.excluded_dice.push(inner.to_string());
                } else if let Some(inner) = token.strip_prefix('~').and_then(|s| s.strip_suffix('~'))
                {
                    parsed.extra_other.push(inner.to_string());
                } else {
                    parsed.extra_kept.push(token);
                }
            }
            tail = rem.trim();
        }
    }

    let (mod_part, result_part) = tail.split_once('=')?;
    let mod_trimmed = mod_part.trim();
    if !mod_trimmed.is_empty() {
        parsed.modifier = Some(mod_trimmed.replace(' ', ""));
    }

    let mut result_str = result_part.trim();
    if result_str.ends_with(']') {
        if let Some((before_note, note)) = result_str.rsplit_once(" [vs ") {
            if let Some(inner) = note.strip_suffix(']') {
                parsed.target_result = Some(format!("vs {inner}"));
                result_str = before_note.trim();
            }
        }
    }

    let mut segments = result_str.split(" | ");
    let head = segments.next()?.trim();
    if let Some((tot, tgt)) = head.split_once(" (") {
        parsed.headline_total = tot.trim().to_string();
        if parsed.target_result.is_none() {
            if let Some(inner) = tgt.strip_suffix(')') {
                parsed.target_result = Some(inner.trim().to_string());
            }
        }
    } else {
        parsed.headline_total = head.to_string();
    }

    for seg in segments {
        let seg = seg.trim();
        if seg == "All Excluded" {
            parsed.headline_total = String::from("All Excluded");
        } else if seg.starts_with("Effect ") {
            parsed.effect = Some(seg.to_string());
        } else if seg.starts_with("Excluded") {
            parsed.excluded_note = Some(seg.to_string());
        }
    }

    finalize_verdict_flags(&mut parsed);
    Some(parsed)
}

fn finalize_verdict_flags(parsed: &mut ParsedRollSummary) {
    parsed.is_fail = parsed.headline_total == "All Excluded"
        || parsed
            .target_result
            .as_deref()
            .is_some_and(|t| t.contains(": Fail") || t.contains(": Crit Fail"));
    parsed.is_pass = !parsed.is_fail
        && parsed
            .target_result
            .as_deref()
            .is_some_and(|t| t.contains(": Pass") || t.contains(": Crit Pass") || t.contains(": +"));
}

fn strip_trailing_comment(input: &str) -> &str {
    let mut in_bracket = false;
    for (idx, ch) in input.char_indices() {
        match ch {
            '[' if !in_bracket => in_bracket = true,
            ']' if in_bracket => in_bracket = false,
            '#' if !in_bracket => return &input[..idx],
            _ => {}
        }
    }
    input
}

fn format_raw_expression(stripped: &str) -> String {
    let trimmed = stripped.trim();
    if !trimmed.contains('[') {
        trimmed.chars().filter(|c| !c.is_whitespace()).collect()
    } else {
        trimmed.to_string()
    }
}

fn split_pool_parts(body: &str) -> Result<Vec<&str>, DiceError> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut in_bracket = false;
    let mut start = 0usize;

    for (idx, ch) in body.char_indices() {
        match ch {
            '[' if !in_bracket => in_bracket = true,
            ']' if in_bracket => in_bracket = false,
            '(' if !in_bracket => depth += 1,
            ')' if !in_bracket => {
                if depth == 0 {
                    return Err(DiceError::InvalidSyntax(body.to_string()));
                }
                depth -= 1;
            }
            ';' if !in_bracket && depth == 0 => {
                parts.push(&body[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    if in_bracket || depth != 0 {
        return Err(DiceError::InvalidSyntax(body.to_string()));
    }
    parts.push(&body[start..]);
    Ok(parts)
}

fn parse_pool_expression(raw: String, stripped: &str) -> Result<DiceExpression, DiceError> {
    let trimmed = stripped.trim();
    let bytes = trimmed.as_bytes();
    let open_idx = 4usize; // right after "pool"
    let mut depth = 0usize;
    let mut in_bracket = false;
    let mut close_idx = None;
    let mut idx = open_idx;
    while idx < bytes.len() {
        let ch = trimmed[idx..].chars().next().unwrap();
        match ch {
            '[' if !in_bracket => in_bracket = true,
            ']' if in_bracket => in_bracket = false,
            '(' if !in_bracket => depth += 1,
            ')' if !in_bracket => {
                depth -= 1;
                if depth == 0 {
                    close_idx = Some(idx);
                    break;
                }
            }
            _ => {}
        }
        idx += ch.len_utf8();
    }

    let Some(close_pos) = close_idx else {
        return Err(DiceError::InvalidSyntax(trimmed.to_string()));
    };
    let trailing = trimmed[close_pos + 1..].trim();
    if !trailing.is_empty() {
        let mut p = ExprParser::new(trailing);
        p.consume_annotations()?;
        p.skip_ws();
        if !p.is_eof() {
            return Err(DiceError::InvalidSyntax(trailing.to_string()));
        }
    }

    let body = &trimmed[open_idx + 1..close_pos];
    let parts_vec = split_pool_parts(body)?;
    let mut parts = parts_vec.into_iter();
    let inner = parts
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| DiceError::InvalidSyntax(trimmed.to_string()))?;

    let root = parse_expr_node(inner)?;
    if !root.contains_dice() || !root.is_additive_dice_compatible() {
        return Err(DiceError::InvalidSyntax(trimmed.to_string()));
    }

    let mut pool = PoolDirectives {
        keep_highest: None,
        exclude_face: None,
        exclude_max: None,
        effect_count: 0,
        target: None,
        tie_wins: false,
        margin_step: None,
        degree_step: None,
        nat_shift: false,
        extra_terms: Vec::new(),
    };

    for dir_raw in parts {
        let dir: String = dir_raw.chars().filter(|c| !c.is_whitespace()).collect();
        if dir.is_empty() {
            return Err(DiceError::InvalidSyntax(trimmed.to_string()));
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
        } else if let Some(val) = lower.strip_prefix("degree_step=") {
            let step: i32 = val
                .parse()
                .map_err(|_| DiceError::InvalidSyntax(dir.to_string()))?;
            if step <= 0 {
                return Err(DiceError::InvalidBounds(dir.to_string()));
            }
            pool.degree_step = Some(step);
        } else if lower == "nat_shift" {
            pool.nat_shift = true;
        } else if dir_raw.trim().len() >= 6 && dir_raw.trim()[..6].eq_ignore_ascii_case("extra=") {
            let eq_idx = dir_raw.find('=').unwrap();
            let val = dir_raw[eq_idx + 1..].trim();
            if val.is_empty() {
                return Err(DiceError::InvalidSyntax(dir_raw.trim().to_string()));
            }
            let extra = parse_expr_node(val)?;
            if !extra.is_additive_dice_compatible() {
                return Err(DiceError::InvalidSyntax(dir_raw.trim().to_string()));
            }
            pool.extra_terms.push(extra);
        } else {
            return Err(DiceError::InvalidSyntax(dir.to_string()));
        }
    }

    Ok(DiceExpression {
        raw,
        root,
        pool: Some(pool),
    })
}

pub fn parse_expression(input: &str) -> Result<DiceExpression, DiceError> {
    let stripped = strip_trailing_comment(input);
    let trimmed = stripped.trim();
    if trimmed.is_empty() {
        return Err(DiceError::EmptyExpression);
    }
    let raw = format_raw_expression(stripped);

    if trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case("pool(") {
        return parse_pool_expression(raw, stripped);
    }

    let root = parse_expr_node(trimmed)?;
    Ok(DiceExpression {
        raw,
        root,
        pool: None,
    })
}

fn parse_expr_node(input: &str) -> Result<ExprNode, DiceError> {
    let mut parser = ExprParser::new(input);
    let node = parser.parse_add()?;
    parser.skip_ws();
    if !parser.is_eof() {
        return Err(DiceError::InvalidSyntax(parser.rest().to_string()));
    }
    Ok(node)
}

struct ExprParser<'a> {
    src: &'a str,
    pos: usize,
}

impl<'a> ExprParser<'a> {
    fn new(src: &'a str) -> Self {
        Self { src, pos: 0 }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.rest().chars().next() {
            if ch.is_whitespace() {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn starts_with_ignore_ascii_case(&self, pat: &str) -> bool {
        let r = self.rest();
        r.len() >= pat.len() && r.is_char_boundary(pat.len()) && r[..pat.len()].eq_ignore_ascii_case(pat)
    }

    fn take_digits(&mut self) -> Option<&'a str> {
        let start = self.pos;
        for b in self.rest().bytes() {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        (self.pos > start).then(|| &self.src[start..self.pos])
    }

    fn consume_annotations(&mut self) -> Result<(), DiceError> {
        loop {
            let saved = self.pos;
            self.skip_ws();
            if self.rest().starts_with('[') {
                self.pos += 1;
                if let Some(close_rel) = self.rest().find(']') {
                    self.pos += close_rel + 1;
                } else {
                    return Err(DiceError::InvalidSyntax(self.src[saved..].to_string()));
                }
            } else {
                self.pos = saved;
                break;
            }
        }
        Ok(())
    }

    fn parse_add(&mut self) -> Result<ExprNode, DiceError> {
        let mut left = self.parse_mul()?;
        loop {
            self.skip_ws();
            let op = if self.rest().starts_with('+') {
                self.pos += 1;
                BinOp::Add
            } else if self.rest().starts_with('-') {
                self.pos += 1;
                BinOp::Sub
            } else {
                break;
            };
            let right = self.parse_mul()?;
            left = ExprNode::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_mul(&mut self) -> Result<ExprNode, DiceError> {
        let mut left = self.parse_unary()?;
        loop {
            self.skip_ws();
            let op = if self.rest().starts_with('*') {
                self.pos += 1;
                BinOp::Mul
            } else if self.rest().starts_with("//") {
                self.pos += 2;
                BinOp::FloorDiv
            } else if self.rest().starts_with('/') {
                self.pos += 1;
                BinOp::Div
            } else if self.rest().starts_with('%') {
                self.pos += 1;
                BinOp::Mod
            } else {
                break;
            };
            let right = self.parse_unary()?;
            if matches!(op, BinOp::Div | BinOp::FloorDiv | BinOp::Mod)
                && !right.contains_dice()
                && eval_const_node(&right)? == 0
            {
                return Err(DiceError::InvalidBounds(String::from("division by zero")));
            }
            left = ExprNode::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<ExprNode, DiceError> {
        self.skip_ws();
        if self.rest().starts_with('+') {
            self.pos += 1;
            let expr = self.parse_unary()?;
            Ok(ExprNode::Unary {
                op: UnaryOp::Plus,
                expr: Box::new(expr),
            })
        } else if self.rest().starts_with('-') {
            self.pos += 1;
            let expr = self.parse_unary()?;
            Ok(ExprNode::Unary {
                op: UnaryOp::Minus,
                expr: Box::new(expr),
            })
        } else {
            self.parse_primary()
        }
    }

    fn parse_primary(&mut self) -> Result<ExprNode, DiceError> {
        self.skip_ws();
        if self.is_eof() {
            return Err(DiceError::InvalidSyntax(self.src.to_string()));
        }

        if self.rest().starts_with('(') {
            let start = self.pos;
            self.pos += 1;
            let inner = self.parse_add()?;
            self.skip_ws();
            if !self.rest().starts_with(')') {
                return Err(DiceError::InvalidSyntax(self.src[start..].to_string()));
            }
            self.pos += 1;
            self.consume_annotations()?;
            return Ok(inner);
        }

        let term_start = self.pos;
        let digits = self.take_digits();

        let node = if self.starts_with_ignore_ascii_case("d") {
            let count: u32 = match digits {
                None => 1,
                Some(s) => s
                    .parse()
                    .map_err(|_| DiceError::InvalidBounds(self.src[term_start..].to_string()))?,
            };
            self.pos += 1; // consume 'd'/'D'
            let Some(sides_str) = self.take_digits() else {
                return Err(DiceError::InvalidSyntax(self.src[term_start..].to_string()));
            };
            let sides: u32 = sides_str
                .parse()
                .map_err(|_| DiceError::InvalidBounds(self.src[term_start..].to_string()))?;

            if count == 0 || count > 1_000 || sides == 0 || sides > 10_000 {
                return Err(DiceError::InvalidBounds(self.src[term_start..].to_string()));
            }

            let mods = self.parse_dice_mods(count, sides, term_start)?;
            ExprNode::Dice { count, sides, mods }
        } else if let Some(num_str) = digits {
            let val: i32 = num_str
                .parse()
                .map_err(|_| DiceError::InvalidBounds(num_str.to_string()))?;
            ExprNode::Number(val)
        } else {
            return Err(DiceError::InvalidSyntax(self.rest().to_string()));
        };

        self.consume_annotations()?;
        Ok(node)
    }

    fn parse_selector(&mut self, ctx_start: usize) -> Result<ValueSelector, DiceError> {
        let ctor: fn(i32) -> ValueSelector = if self.rest().starts_with("<=") {
            self.pos += 2;
            ValueSelector::Le
        } else if self.rest().starts_with(">=") {
            self.pos += 2;
            ValueSelector::Ge
        } else if self.rest().starts_with('<') {
            self.pos += 1;
            ValueSelector::Lt
        } else if self.rest().starts_with('>') {
            self.pos += 1;
            ValueSelector::Gt
        } else if self.rest().starts_with('=') {
            self.pos += 1;
            ValueSelector::Eq
        } else {
            ValueSelector::Eq
        };

        let Some(num_str) = self.take_digits() else {
            return Err(DiceError::InvalidSyntax(self.src[ctx_start..].to_string()));
        };
        let n: i32 = num_str
            .parse()
            .map_err(|_| DiceError::InvalidBounds(self.src[ctx_start..].to_string()))?;
        Ok(ctor(n))
    }

    fn starts_with_selector(&self) -> bool {
        self.rest()
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_digit() || matches!(b, b'<' | b'>' | b'='))
    }

    fn parse_u32_param(&mut self, ctx_start: usize) -> Result<u32, DiceError> {
        let Some(num_str) = self.take_digits() else {
            return Err(DiceError::InvalidSyntax(self.src[ctx_start..].to_string()));
        };
        num_str
            .parse()
            .map_err(|_| DiceError::InvalidBounds(self.src[ctx_start..].to_string()))
    }

    fn parse_dice_mods(
        &mut self,
        count: u32,
        sides: u32,
        term_start: usize,
    ) -> Result<Vec<DiceMod>, DiceError> {
        let mut mods = Vec::new();
        let mut has_explode_before = false;

        loop {
            let m = if self.starts_with_ignore_ascii_case("kh") {
                self.pos += 2;
                let k = self.parse_u32_param(term_start)?;
                if k == 0 || (!has_explode_before && k > count) {
                    return Err(DiceError::InvalidBounds(self.src[term_start..self.pos].to_string()));
                }
                DiceMod::KeepHighest(k)
            } else if self.starts_with_ignore_ascii_case("kl") {
                self.pos += 2;
                let k = self.parse_u32_param(term_start)?;
                if k == 0 || (!has_explode_before && k > count) {
                    return Err(DiceError::InvalidBounds(self.src[term_start..self.pos].to_string()));
                }
                DiceMod::KeepLowest(k)
            } else if self.starts_with_ignore_ascii_case("dh") {
                self.pos += 2;
                let n = self.parse_u32_param(term_start)?;
                if n == 0 || (!has_explode_before && n >= count) {
                    return Err(DiceError::InvalidBounds(self.src[term_start..self.pos].to_string()));
                }
                DiceMod::DropHighest(n)
            } else if self.starts_with_ignore_ascii_case("dl") {
                self.pos += 2;
                let n = self.parse_u32_param(term_start)?;
                if n == 0 || (!has_explode_before && n >= count) {
                    return Err(DiceError::InvalidBounds(self.src[term_start..self.pos].to_string()));
                }
                DiceMod::DropLowest(n)
            } else if self.starts_with_ignore_ascii_case("ro") {
                self.pos += 2;
                let sel = self.parse_selector(term_start)?;
                DiceMod::RerollOnce(sel)
            } else if self.starts_with_ignore_ascii_case("rr") {
                self.pos += 2;
                let sel = self.parse_selector(term_start)?;
                if sel.matches_all_faces(sides) {
                    return Err(DiceError::InvalidBounds(self.src[term_start..self.pos].to_string()));
                }
                DiceMod::RerollRecursive(sel)
            } else if self.starts_with_ignore_ascii_case("ra") {
                self.pos += 2;
                let sel = if self.starts_with_selector() {
                    Some(self.parse_selector(term_start)?)
                } else {
                    None
                };
                has_explode_before = true;
                DiceMod::ExplodeOnce(sel)
            } else if self.starts_with_ignore_ascii_case("mi") {
                self.pos += 2;
                let v = self.parse_u32_param(term_start)? as i32;
                if v <= 0 || v > sides as i32 {
                    return Err(DiceError::InvalidBounds(self.src[term_start..self.pos].to_string()));
                }
                DiceMod::MinValue(v)
            } else if self.starts_with_ignore_ascii_case("ma") {
                self.pos += 2;
                let v = self.parse_u32_param(term_start)? as i32;
                if v <= 0 || v > sides as i32 {
                    return Err(DiceError::InvalidBounds(self.src[term_start..self.pos].to_string()));
                }
                DiceMod::MaxValue(v)
            } else if self.starts_with_ignore_ascii_case("k") {
                self.pos += 1;
                if self.rest().as_bytes().first().is_some_and(u8::is_ascii_digit) {
                    let k = self.parse_u32_param(term_start)?;
                    if k == 0 || (!has_explode_before && k > count) {
                        return Err(DiceError::InvalidBounds(self.src[term_start..self.pos].to_string()));
                    }
                    DiceMod::KeepHighest(k)
                } else {
                    let sel = self.parse_selector(term_start)?;
                    DiceMod::KeepSelector(sel)
                }
            } else if self.starts_with_ignore_ascii_case("p") {
                self.pos += 1;
                let sel = self.parse_selector(term_start)?;
                DiceMod::DropSelector(sel)
            } else if self.starts_with_ignore_ascii_case("e") {
                self.pos += 1;
                let sel = if self.starts_with_selector() {
                    Some(self.parse_selector(term_start)?)
                } else {
                    None
                };
                let effective = sel.unwrap_or(ValueSelector::Eq(sides as i32));
                if effective.matches_all_faces(sides) {
                    return Err(DiceError::InvalidBounds(self.src[term_start..self.pos].to_string()));
                }
                has_explode_before = true;
                DiceMod::ExplodeRecursive(sel)
            } else {
                break;
            };
            mods.push(m);
        }

        Ok(mods)
    }
}

pub fn evaluate(input: &str) -> Result<RollOutcome, DiceError> {
    let mut rng = rand::thread_rng();
    evaluate_with_rng(input, &mut rng)
}

pub fn evaluate_seeded(input: &str, seed: u64) -> Result<RollOutcome, DiceError> {
    use rand::SeedableRng;
    let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
    evaluate_with_rng(input, &mut rng)
}

const DIE_LADDER: [u32; 5] = [4, 6, 8, 10, 12];

fn roll_dice_node<R: Rng + ?Sized>(
    sign: i32,
    count: u32,
    sides: u32,
    mods: &[DiceMod],
    exclude_face: Option<i32>,
    exclude_max: Option<i32>,
    rng: &mut R,
) -> Result<(Vec<DieRoll>, i32), DiceError> {
    let roll_one = |rng: &mut R| {
        let value = rng.gen_range(1..=sides as i32);
        let excluded = is_excluded_face(value, exclude_face, exclude_max);
        DieRoll {
            sides,
            value,
            kept: !excluded,
            excluded,
            sign,
        }
    };

    let mut rolls: Vec<DieRoll> = (0..count as usize).map(|_| roll_one(rng)).collect();

    for &m in mods {
        let active_indices: Vec<usize> = rolls
            .iter()
            .enumerate()
            .filter(|(_, r)| r.kept && !r.excluded)
            .map(|(idx, _)| idx)
            .collect();

        match m {
            DiceMod::KeepHighest(k) => {
                let mut sorted = active_indices;
                sorted.sort_by(|&a, &b| rolls[b].value.cmp(&rolls[a].value).then_with(|| a.cmp(&b)));
                for idx in sorted.into_iter().skip(k as usize) {
                    rolls[idx].kept = false;
                }
            }
            DiceMod::KeepLowest(k) => {
                let mut sorted = active_indices;
                sorted.sort_by(|&a, &b| rolls[a].value.cmp(&rolls[b].value).then_with(|| a.cmp(&b)));
                for idx in sorted.into_iter().skip(k as usize) {
                    rolls[idx].kept = false;
                }
            }
            DiceMod::DropHighest(n) => {
                if n as usize >= active_indices.len() && !active_indices.is_empty() {
                    return Err(DiceError::InvalidBounds(format!("dh{n}")));
                }
                let mut sorted = active_indices;
                sorted.sort_by(|&a, &b| rolls[b].value.cmp(&rolls[a].value).then_with(|| a.cmp(&b)));
                for idx in sorted.into_iter().take(n as usize) {
                    rolls[idx].kept = false;
                }
            }
            DiceMod::DropLowest(n) => {
                if n as usize >= active_indices.len() && !active_indices.is_empty() {
                    return Err(DiceError::InvalidBounds(format!("dl{n}")));
                }
                let mut sorted = active_indices;
                sorted.sort_by(|&a, &b| rolls[a].value.cmp(&rolls[b].value).then_with(|| a.cmp(&b)));
                for idx in sorted.into_iter().take(n as usize) {
                    rolls[idx].kept = false;
                }
            }
            DiceMod::KeepSelector(sel) => {
                for idx in active_indices {
                    if !sel.matches(rolls[idx].value) {
                        rolls[idx].kept = false;
                    }
                }
            }
            DiceMod::DropSelector(sel) => {
                for idx in active_indices {
                    if sel.matches(rolls[idx].value) {
                        rolls[idx].kept = false;
                    }
                }
            }
            DiceMod::RerollOnce(sel) => {
                for idx in active_indices {
                    if sel.matches(rolls[idx].value) {
                        rolls[idx].kept = false;
                        rolls.push(roll_one(rng));
                    }
                }
            }
            DiceMod::RerollRecursive(sel) => {
                for idx in active_indices {
                    let mut cur = idx;
                    let mut rerolls = 0usize;
                    while sel.matches(rolls[cur].value) {
                        if rerolls >= MAX_REROLLS_PER_DIE {
                            return Err(DiceError::InvalidBounds(format!(
                                "reroll limit exceeded on d{sides}"
                            )));
                        }
                        rerolls += 1;
                        rolls[cur].kept = false;
                        rolls.push(roll_one(rng));
                        cur = rolls.len() - 1;
                    }
                }
            }
            DiceMod::ExplodeRecursive(opt_sel) => {
                let sel = opt_sel.unwrap_or(ValueSelector::Eq(sides as i32));
                let mut queue: VecDeque<usize> = active_indices.into();
                let mut explosions = 0usize;
                while let Some(idx) = queue.pop_front() {
                    if sel.matches(rolls[idx].value) {
                        if explosions >= MAX_EXPLOSIONS_PER_TERM {
                            return Err(DiceError::InvalidBounds(format!(
                                "explode limit exceeded on d{sides}"
                            )));
                        }
                        explosions += 1;
                        rolls.push(roll_one(rng));
                        queue.push_back(rolls.len() - 1);
                    }
                }
            }
            DiceMod::ExplodeOnce(opt_sel) => {
                let sel = opt_sel.unwrap_or(ValueSelector::Eq(sides as i32));
                if active_indices.iter().any(|&idx| sel.matches(rolls[idx].value)) {
                    rolls.push(roll_one(rng));
                }
            }
            DiceMod::MinValue(min_v) => {
                for idx in active_indices {
                    if rolls[idx].value < min_v {
                        rolls[idx].value = min_v;
                        rolls[idx].excluded =
                            is_excluded_face(rolls[idx].value, exclude_face, exclude_max);
                        rolls[idx].kept = !rolls[idx].excluded;
                    }
                }
            }
            DiceMod::MaxValue(max_v) => {
                for idx in active_indices {
                    if rolls[idx].value > max_v {
                        rolls[idx].value = max_v;
                        rolls[idx].excluded =
                            is_excluded_face(rolls[idx].value, exclude_face, exclude_max);
                        rolls[idx].kept = !rolls[idx].excluded;
                    }
                }
            }
        }
    }

    let term_sum: i32 = rolls
        .iter()
        .filter(|r| r.kept && !r.excluded)
        .map(|r| r.sign * r.value)
        .sum();
    Ok((rolls, term_sum))
}

fn eval_ast_node<R: Rng + ?Sized>(
    node: &ExprNode,
    sign: i32,
    all_rolls: &mut Vec<DieRoll>,
    rng: &mut R,
) -> Result<(i32, i32), DiceError> {
    if !node.contains_dice() {
        let val = eval_const_node(node)?;
        return Ok((sign * val, sign * val));
    }

    match node {
        ExprNode::Number(v) => Ok((sign * v, sign * v)),
        ExprNode::Dice { count, sides, mods } => {
            let (rolled, total) = roll_dice_node(sign, *count, *sides, mods, None, None, rng)?;
            all_rolls.extend(rolled);
            Ok((total, 0))
        }
        ExprNode::Unary { op, expr } => {
            let next_sign = match op {
                UnaryOp::Plus => sign,
                UnaryOp::Minus => -sign,
            };
            eval_ast_node(expr, next_sign, all_rolls, rng)
        }
        ExprNode::Binary { op, left, right } => match op {
            BinOp::Add => {
                let (lv, lm) = eval_ast_node(left, sign, all_rolls, rng)?;
                let (rv, rm) = eval_ast_node(right, sign, all_rolls, rng)?;
                Ok((lv.wrapping_add(rv), lm.wrapping_add(rm)))
            }
            BinOp::Sub => {
                let (lv, lm) = eval_ast_node(left, sign, all_rolls, rng)?;
                let (rv, rm) = eval_ast_node(right, -sign, all_rolls, rng)?;
                Ok((lv.wrapping_add(rv), lm.wrapping_add(rm)))
            }
            BinOp::Mul => {
                let (lv, _) = eval_ast_node(left, 1, all_rolls, rng)?;
                let (rv, _) = eval_ast_node(right, 1, all_rolls, rng)?;
                Ok((sign * lv.wrapping_mul(rv), 0))
            }
            BinOp::Div => {
                let (lv, _) = eval_ast_node(left, 1, all_rolls, rng)?;
                let (rv, _) = eval_ast_node(right, 1, all_rolls, rng)?;
                if rv == 0 {
                    return Err(DiceError::InvalidBounds(String::from("division by zero")));
                }
                Ok((sign * lv.wrapping_div(rv), 0))
            }
            BinOp::FloorDiv => {
                let (lv, _) = eval_ast_node(left, 1, all_rolls, rng)?;
                let (rv, _) = eval_ast_node(right, 1, all_rolls, rng)?;
                if rv == 0 {
                    return Err(DiceError::InvalidBounds(String::from("division by zero")));
                }
                let q = (lv as f64 / rv as f64).floor() as i32;
                Ok((sign * q, 0))
            }
            BinOp::Mod => {
                let (lv, _) = eval_ast_node(left, 1, all_rolls, rng)?;
                let (rv, _) = eval_ast_node(right, 1, all_rolls, rng)?;
                if rv == 0 {
                    return Err(DiceError::InvalidBounds(String::from("modulo by zero")));
                }
                Ok((sign * lv.wrapping_rem(rv), 0))
            }
        },
    }
}

fn eval_const_node(node: &ExprNode) -> Result<i32, DiceError> {
    match node {
        ExprNode::Number(v) => Ok(*v),
        ExprNode::Dice { .. } => Err(DiceError::InvalidSyntax(String::from("unexpected die"))),
        ExprNode::Unary { op, expr } => {
            let v = eval_const_node(expr)?;
            Ok(match op {
                UnaryOp::Plus => v,
                UnaryOp::Minus => -v,
            })
        }
        ExprNode::Binary { op, left, right } => {
            let l = eval_const_node(left)?;
            let r = eval_const_node(right)?;
            match op {
                BinOp::Add => Ok(l.wrapping_add(r)),
                BinOp::Sub => Ok(l.wrapping_sub(r)),
                BinOp::Mul => Ok(l.wrapping_mul(r)),
                BinOp::Div => {
                    if r == 0 {
                        Err(DiceError::InvalidBounds(String::from("division by zero")))
                    } else {
                        Ok(l.wrapping_div(r))
                    }
                }
                BinOp::FloorDiv => {
                    if r == 0 {
                        Err(DiceError::InvalidBounds(String::from("division by zero")))
                    } else {
                        Ok((l as f64 / r as f64).floor() as i32)
                    }
                }
                BinOp::Mod => {
                    if r == 0 {
                        Err(DiceError::InvalidBounds(String::from("modulo by zero")))
                    } else {
                        Ok(l.wrapping_rem(r))
                    }
                }
            }
        }
    }
}

struct PoolRollAcc<'a> {
    exclude_face: Option<i32>,
    exclude_max: Option<i32>,
    rolls: &'a mut Vec<DieRoll>,
    eligible: Option<&'a mut Vec<bool>>,
    modifier: &'a mut i32,
}

fn collect_pool_branch<R: Rng + ?Sized>(
    node: &ExprNode,
    sign: i32,
    acc: &mut PoolRollAcc<'_>,
    rng: &mut R,
) -> Result<(), DiceError> {
    if !node.contains_dice() {
        *acc.modifier += sign * eval_const_node(node)?;
        return Ok(());
    }
    match node {
        ExprNode::Number(v) => *acc.modifier += sign * *v,
        ExprNode::Dice { count, sides, mods } => {
            let (rolled, _) = roll_dice_node(
                sign,
                *count,
                *sides,
                mods,
                acc.exclude_face,
                acc.exclude_max,
                rng,
            )?;
            if let Some(elig) = acc.eligible.as_deref_mut() {
                for r in &rolled {
                    elig.push(r.kept);
                }
            }
            acc.rolls.extend(rolled);
        }
        ExprNode::Unary { op, expr } => {
            let next_sign = match op {
                UnaryOp::Plus => sign,
                UnaryOp::Minus => -sign,
            };
            collect_pool_branch(expr, next_sign, acc, rng)?;
        }
        ExprNode::Binary { op, left, right } => match op {
            BinOp::Add | BinOp::Sub => {
                collect_pool_branch(left, sign, acc, rng)?;
                let right_sign = if *op == BinOp::Sub { -sign } else { sign };
                collect_pool_branch(right, right_sign, acc, rng)?;
            }
            BinOp::Mul | BinOp::Div | BinOp::FloorDiv | BinOp::Mod => {
                return Err(DiceError::InvalidSyntax(String::from(
                    "invalid arithmetic inside pool",
                )));
            }
        },
    }
    Ok(())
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
    let mut main_eligible = Vec::new();

    if let Some(pool) = &expr.pool {
        let mut main_acc = PoolRollAcc {
            exclude_face: None,
            exclude_max: None,
            rolls: &mut all_rolls,
            eligible: Some(&mut main_eligible),
            modifier: &mut modifier,
        };
        collect_pool_branch(&expr.root, 1, &mut main_acc, rng)?;
        for extra_node in &pool.extra_terms {
            let mut extra_acc = PoolRollAcc {
                exclude_face: pool.exclude_face,
                exclude_max: pool.exclude_max,
                rolls: &mut extra_rolls,
                eligible: None,
                modifier: &mut modifier,
            };
            collect_pool_branch(extra_node, 1, &mut extra_acc, rng)?;
        }
    } else {
        let (eval_total, eval_mod) = eval_ast_node(&expr.root, 1, &mut all_rolls, rng)?;
        total = eval_total;
        modifier = eval_mod;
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
        degree_step: None,
        nat_shift: false,
        degree: None,
        excluded_face: None,
        excluded_max: None,
        excluded_count: 0,
    };

    if let Some(pool) = &expr.pool {
        apply_pool_directives_filtered(&mut outcome, pool, Some(&main_eligible));
    }

    Ok(outcome)
}

#[allow(dead_code)]
fn apply_pool_directives(outcome: &mut RollOutcome, pool: &PoolDirectives) {
    apply_pool_directives_filtered(outcome, pool, None);
}

fn apply_pool_directives_filtered(
    outcome: &mut RollOutcome,
    pool: &PoolDirectives,
    term_eligible: Option<&[bool]>,
) {
    let is_eligible = |idx: usize| -> bool {
        term_eligible.is_none_or(|mask| mask.get(idx).copied().unwrap_or(false))
    };

    outcome.excluded_face = pool.exclude_face;
    outcome.excluded_max = pool.exclude_max;
    outcome.all_excluded = false;
    outcome.effect_dice.clear();
    outcome.effect_overflow = 0;
    outcome.effect_sides = None;
    outcome.target = pool.target;
    outcome.beat_target = None;
    outcome.margin_steps = 0;
    outcome.degree_step = pool.degree_step;
    outcome.nat_shift = pool.nat_shift;
    outcome.degree = None;

    if pool.exclude_face.is_some() || pool.exclude_max.is_some() {
        for (idx, roll) in outcome.rolls.iter_mut().enumerate() {
            if is_eligible(idx) && is_excluded_face(roll.value, pool.exclude_face, pool.exclude_max) {
                roll.excluded = true;
                roll.kept = false;
            }
        }
    }
    outcome.excluded_count = outcome.rolls.iter().filter(|r| r.excluded).count()
        + outcome.extra_rolls.iter().filter(|r| r.excluded).count();

    let any_eligible = outcome.rolls.iter().enumerate().any(|(i, _)| is_eligible(i));
    let all_eligible_excluded = any_eligible
        && outcome
            .rolls
            .iter()
            .enumerate()
            .filter(|(i, _)| is_eligible(*i))
            .all(|(_, r)| r.excluded);

    if (pool.exclude_face.is_some() || pool.exclude_max.is_some()) && all_eligible_excluded {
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
            .filter(|(idx, r)| is_eligible(*idx) && !r.excluded)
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
            .enumerate()
            .filter(|(idx, r)| is_eligible(*idx) && !r.excluded && !r.kept)
            .map(|(_, r)| r.sides)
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
        if let Some(step) = pool.degree_step {
            let deg = evaluate_degree(
                outcome.total,
                t,
                pool.tie_wins,
                step,
                pool.nat_shift,
                &outcome.rolls,
            );
            outcome.degree = Some(deg);
            outcome.beat_target = Some(deg > 0);
        } else {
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
            degree_step: None,
            nat_shift: false,
            degree: None,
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
                degree_step: None,
                nat_shift: false,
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
        assert!(outcome.summary().contains("| Effect d10 |"));
        assert!(outcome.summary().contains("| Excluded(1): 1 [d6:1]"));
        assert!(!outcome.summary().contains('!'));
        assert!(!outcome.summary().contains('~'));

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
                degree_step: None,
                nat_shift: false,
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
                degree_step: None,
                nat_shift: false,
                extra_terms: Vec::new(),
            },
        );
        assert!(all_excluded.all_excluded);
        assert_eq!(all_excluded.total, 0);
        assert_eq!(all_excluded.effect_sides, None);
        assert!(all_excluded.effect_dice.is_empty());
        assert_eq!(all_excluded.beat_target, Some(false));
        assert_eq!(all_excluded.excluded_count, 2);
        assert!(all_excluded.summary().starts_with("All Excluded (vs 7: Fail)"));
        assert!(all_excluded.summary().contains("| Excluded(1): 2 [d8:1, d6:1]"));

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
            degree_step: None,
            nat_shift: false,
            degree: None,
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
            degree_step: None,
            nat_shift: false,
            degree: None,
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
            degree_step: None,
            nat_shift: false,
            degree: None,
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
        let extra_summary = extra_res.summary();
        assert!(
            extra_summary.contains("| Extra: ")
                || extra_summary.contains("| Extra Unkept: ")
                || extra_summary.contains("| Excluded(1): ")
        );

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
            degree_step: None,
            nat_shift: false,
            degree: None,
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
        assert!(outcome.summary().contains("| Effect d4 |"));
        assert!(outcome.summary().contains("| Excluded(<=2): 2 [d12:2, d10:1]"));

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
            degree_step: None,
            nat_shift: false,
            degree: None,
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
            .starts_with("All Excluded (vs 7: Fail) | Excluded(<=2): 2 [d8:2, d6:1]"));
    }

    #[test]
    fn formats_and_parses_human_readable_roll_summaries_and_legacy_entries() {
        let mut rng = StdRng::seed_from_u64(42);
        let std_roll = evaluate_with_rng("2d20kh1+5", &mut rng).unwrap();
        let std_msg = format!("[Athletics (Advantage)] {}", std_roll.summary_with_target(Some(15)));
        let parsed_std = parse_roll_log_content(&std_msg).expect("parsed standard roll");
        assert_eq!(parsed_std.header.as_deref(), Some("Athletics (Advantage)"));
        assert_eq!(parsed_std.headline_total, std_roll.total.to_string());
        assert!(parsed_std.target_result.as_deref().unwrap().starts_with("vs 15:"));
        assert_eq!(parsed_std.kept_dice.len(), 1);
        assert_eq!(parsed_std.unkept_dice.len(), 1);
        assert_eq!(parsed_std.modifier.as_deref(), Some("+5"));
        assert_eq!(parsed_std.expression.as_deref(), Some("2d20kh1+5"));

        // Legacy `=> [...]` log entry remains parseable without raw sigils.
        let legacy = "[Keep 3 (1 PP)] pool(d12+d10+d8+d6;keep=2;exclude=1;effect) => [d12:9, ~d8:3~, !d6:1!] + extra[d6:5, ~d4:2~] + 1 = 15 (vs 10: +5, +1 step) | Effect d10 | Excluded(1): 1";
        let parsed_legacy = parse_roll_log_content(legacy).expect("parsed legacy roll");
        assert_eq!(parsed_legacy.header.as_deref(), Some("Keep 3 (1 PP)"));
        assert_eq!(parsed_legacy.headline_total, "15");
        assert_eq!(parsed_legacy.target_result.as_deref(), Some("vs 10: +5, +1 step"));
        assert!(parsed_legacy.is_pass);
        assert_eq!(parsed_legacy.effect.as_deref(), Some("Effect d10"));
        assert_eq!(parsed_legacy.kept_dice, vec!["d12:9"]);
        assert_eq!(parsed_legacy.unkept_dice, vec!["d8:3"]);
        assert_eq!(parsed_legacy.excluded_dice, vec!["d6:1"]);
        assert_eq!(parsed_legacy.extra_kept, vec!["d6:5"]);
        assert_eq!(parsed_legacy.extra_other, vec!["d4:2"]);
        assert_eq!(parsed_legacy.modifier.as_deref(), Some("+1"));
        assert_eq!(parsed_legacy.excluded_note.as_deref(), Some("Excluded(1): 1"));

        // Static opposition target entry parses cleanly too.
        let static_opp = "[Opposition -> Vera: Trap] Static Target 11";
        let parsed_opp = parse_roll_log_content(static_opp).expect("parsed static opp");
        assert_eq!(parsed_opp.header.as_deref(), Some("Opposition -> Vera: Trap"));
        assert_eq!(parsed_opp.headline_total, "Static Target 11");

        // Arbitrary plain text returns None.
        assert!(parse_roll_log_content("Session started.").is_none());
    }

    #[test]
    fn evaluates_pool_four_degrees_of_success_and_natural_shifts() {
        assert!(matches!(
            parse_expression("pool(1d20;degree_step=0)"),
            Err(DiceError::InvalidBounds(_))
        ));

        let eval_d20 = |face: i32, modifier: i32, target: i32| {
            let mut outcome = RollOutcome {
                expression: format!("pool(1d20{modifier:+};target={target};tie_wins;degree_step=10;nat_shift)"),
                rolls: vec![DieRoll {
                    sides: 20,
                    value: face,
                    kept: true,
                    excluded: false,
                    sign: 1,
                }],
                extra_rolls: Vec::new(),
                modifier,
                total: face + modifier,
                effect_sides: None,
                effect_dice: Vec::new(),
                effect_overflow: 0,
                all_excluded: false,
                target: None,
                beat_target: None,
                margin_steps: 0,
                degree_step: None,
                nat_shift: false,
                degree: None,
                excluded_face: None,
                excluded_max: None,
                excluded_count: 0,
            };
            let parsed = parse_expression(&outcome.expression).unwrap();
            apply_pool_directives(&mut outcome, parsed.pool.as_ref().unwrap());
            outcome
        };

        // Threshold boundaries (without natural 1/20).
        let crit_pass = eval_d20(15, 15, 20); // 30 vs 20 (+10) -> Crit Pass
        assert_eq!(crit_pass.degree, Some(2));
        assert_eq!(crit_pass.beat_target, Some(true));
        assert!(crit_pass.summary().contains("(vs 20: Crit Pass (+10))"));

        let pass = eval_d20(10, 10, 20); // 20 vs 20 (+0) -> Pass
        assert_eq!(pass.degree, Some(1));
        assert_eq!(pass.beat_target, Some(true));
        assert!(pass.summary().contains("(vs 20: Pass (+0))"));

        let fail = eval_d20(10, 1, 20); // 11 vs 20 (-9) -> Fail
        assert_eq!(fail.degree, Some(-1));
        assert_eq!(fail.beat_target, Some(false));
        assert!(fail.summary().contains("(vs 20: Fail (-9))"));

        let crit_fail = eval_d20(2, 8, 20); // 10 vs 20 (-10) -> Crit Fail
        assert_eq!(crit_fail.degree, Some(-2));
        assert_eq!(crit_fail.beat_target, Some(false));
        assert!(crit_fail.summary().contains("(vs 20: Crit Fail (-10))"));

        // Natural 20 upgrades Fail -> Pass and Crit Fail -> Fail.
        let nat20_pass = eval_d20(20, -5, 20); // 15 vs 20 (-5: Fail -> Pass)
        assert_eq!(nat20_pass.degree, Some(1));
        assert_eq!(nat20_pass.beat_target, Some(true));
        assert!(nat20_pass.summary().contains("(vs 20: Pass (-5))"));

        let nat20_fail = eval_d20(20, -15, 20); // 5 vs 20 (-15: Crit Fail -> Fail)
        assert_eq!(nat20_fail.degree, Some(-1));
        assert_eq!(nat20_fail.beat_target, Some(false));

        // Natural 1 downgrades Crit Pass -> Pass and Pass -> Fail.
        let nat1_pass = eval_d20(1, 30, 20); // 31 vs 20 (+11: Crit Pass -> Pass)
        assert_eq!(nat1_pass.degree, Some(1));
        assert_eq!(nat1_pass.beat_target, Some(true));

        let nat1_fail = eval_d20(1, 20, 20); // 21 vs 20 (+1: Pass -> Fail)
        assert_eq!(nat1_fail.degree, Some(-1));
        assert_eq!(nat1_fail.beat_target, Some(false));

        // Log parsing flags for Crit Pass / Crit Fail.
        let parsed_cp = parse_roll_log_content(&format!("[Strike] {}", crit_pass.summary())).unwrap();
        assert!(parsed_cp.is_pass);
        assert!(!parsed_cp.is_fail);
        let parsed_cf = parse_roll_log_content(&format!("[Strike] {}", crit_fail.summary())).unwrap();
        assert!(parsed_cf.is_fail);
        assert!(!parsed_cf.is_pass);

        // Fallback target formatting when target is omitted from expression.
        let mut fallback = eval_d20(15, 10, 20);
        fallback.target = None;
        fallback.degree = None;
        assert!(fallback.summary_with_target(Some(15)).contains("(vs 15: Crit Pass (+10))"));
    }

    #[test]
    fn evaluates_avrae_keep_drop_reroll_explode_bounds_math_and_annotations() {
        // Keep highest shorthand `kN` and drop highest/lowest `dhN` / `dlN`.
        let mut rng = StdRng::seed_from_u64(11);
        let kh_short = evaluate_with_rng("4d6k3", &mut rng).unwrap();
        assert_eq!(kh_short.rolls.len(), 4);
        assert_eq!(kh_short.rolls.iter().filter(|r| r.kept).count(), 3);
        let kept_sum: i32 = kh_short.rolls.iter().filter(|r| r.kept).map(|r| r.value).sum();
        assert_eq!(kh_short.total, kept_sum);

        let dl = evaluate_with_rng("4d6dl1", &mut rng).unwrap();
        assert_eq!(dl.rolls.len(), 4);
        assert_eq!(dl.rolls.iter().filter(|r| r.kept).count(), 3);
        let min_val = dl.rolls.iter().map(|r| r.value).min().unwrap();
        assert!(dl.rolls.iter().any(|r| !r.kept && r.value == min_val));

        let dh = evaluate_with_rng("4d6dh2", &mut rng).unwrap();
        assert_eq!(dh.rolls.iter().filter(|r| r.kept).count(), 2);

        // Selector keep (`k>2`) and drop (`p1`).
        let mut rng_sel = StdRng::seed_from_u64(101);
        let k_sel = evaluate_with_rng("6d6k>2p6", &mut rng_sel).unwrap();
        for r in &k_sel.rolls {
            if r.value <= 2 || r.value == 6 {
                assert!(!r.kept);
            } else {
                assert!(r.kept);
            }
        }

        // Reroll once (`ro`) and recursive reroll (`rr`).
        let mut rng_reroll = StdRng::seed_from_u64(5);
        let rr = evaluate_with_rng("6d6rr<=2", &mut rng_reroll).unwrap();
        assert!(rr.rolls.len() >= 6);
        assert!(rr.rolls.iter().filter(|r| r.kept).all(|r| r.value > 2));
        assert_eq!(rr.rolls.iter().filter(|r| r.kept).count(), 6);

        let mut rng_ro = StdRng::seed_from_u64(21);
        let ro = evaluate_with_rng("4d6ro<3", &mut rng_ro).unwrap();
        assert_eq!(ro.rolls.iter().filter(|r| r.kept).count(), 4);

        // Recursive explode (`e`) and explode-once (`ra`).
        let mut rng_exp = StdRng::seed_from_u64(33);
        let exp = evaluate_with_rng("4d4e", &mut rng_exp).unwrap();
        assert!(exp.rolls.iter().all(|r| r.kept));
        assert!(exp.rolls.len() >= 4);

        let mut rng_ra = StdRng::seed_from_u64(19);
        let ra = evaluate_with_rng("3d2ra2", &mut rng_ra).unwrap();
        assert!(ra.rolls.len() <= 4);

        // Min (`mi`) and Max (`ma`) clamping.
        let mut rng_clamp = StdRng::seed_from_u64(77);
        let clamped = evaluate_with_rng("8d6mi3ma4", &mut rng_clamp).unwrap();
        assert!(clamped.rolls.iter().all(|r| (3..=4).contains(&r.value)));

        // Parentheses, arithmetic operators, precedence, annotations `[tag]`, and `# comment`.
        let mut rng_math = StdRng::seed_from_u64(99);
        let math = evaluate_with_rng(
            "(2d4 [fire] + 3) * 2 - 11 // 4 + 7 % 4 # fire spell",
            &mut rng_math,
        )
        .unwrap();
        assert_eq!(math.rolls.len(), 2);
        let dice_sum: i32 = math.rolls.iter().map(|r| r.value).sum();
        assert_eq!(math.total, (dice_sum + 3) * 2 - (11 / 4) + (7 % 4));
        assert_eq!(math.expression, "(2d4 [fire] + 3) * 2 - 11 // 4 + 7 % 4");

        // Division with floor on negative LHS: -7 // 2 == -4 whereas -7 / 2 == -3.
        let floor_neg = evaluate_with_rng("-7 // 2 + (1d1 - 1)", &mut rng_math).unwrap();
        assert_eq!(floor_neg.total, -4);
        let trunc_neg = evaluate_with_rng("-7 / 2 + (1d1 - 1)", &mut rng_math).unwrap();
        assert_eq!(trunc_neg.total, -3);

        // Chained Avrae operators inside `pool(...)`.
        let mut rng_pool = StdRng::seed_from_u64(55);
        let pool_avrae =
            evaluate_with_rng("pool(2d8rr1 + d10; keep=2; effect) # Cortex pool", &mut rng_pool)
                .unwrap();
        assert!(pool_avrae
            .rolls
            .iter()
            .filter(|r| r.kept)
            .all(|r| r.value > 1));

        // Parse & bounds validation for infinite reroll/explode, bad drop/bounds, division by zero, unclosed `[tag]`.
        assert!(matches!(
            parse_expression("1d6rr<=6"),
            Err(DiceError::InvalidBounds(_))
        ));
        assert!(matches!(
            parse_expression("1d1e"),
            Err(DiceError::InvalidBounds(_))
        ));
        assert!(matches!(
            parse_expression("2d6dl2"),
            Err(DiceError::InvalidBounds(_))
        ));
        assert!(matches!(
            parse_expression("2d6mi7"),
            Err(DiceError::InvalidBounds(_))
        ));
        assert!(matches!(
            parse_expression("1d20/0"),
            Err(DiceError::InvalidBounds(_))
        ));
        assert!(matches!(
            parse_expression("1d20 [unclosed"),
            Err(DiceError::InvalidSyntax(_))
        ));
    }

    #[test]
    fn evaluate_seeded_is_deterministic() {
        let first = evaluate_seeded("1d20+5", 42).unwrap();
        let second = evaluate_seeded("1d20+5", 42).unwrap();
        assert_eq!(first, second);
        let kept: Vec<&DieRoll> = first.rolls.iter().filter(|r| r.kept).collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].sides, 20);
        assert!((1..=20).contains(&kept[0].value));
    }
}
