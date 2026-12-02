//! Regent Constellation — v0.111.0-only, MP-only (GH #793).
use super::prelude::*;

/// Constellation (Uncommon, 0 energy + 2 stars, Skill, AnyAlly) — v0.111.0
/// `Cards/Constellation.cs`, `MultiplayerConstraint => MultiplayerOnly`:
///
/// [decompiled C# omitted — see the cited path]
///
/// `AnyAlly` — unplayable in single-player (`card_effects::card_is_any_ally`);
/// in co-op the effect lands on the teammate (`any_ally_card_target`).
pub(crate) fn play_constellation(
    _state: &mut CombatState,
    _t: Option<CreatureUid>,
) -> EffectResult {
    // AnyAlly — unplayable in solo.
    EffectResult::Resolved
}

#[must_use]
pub(crate) const fn spec() -> CardSpec {
    CardSpec {
        id: CardId::Constellation,
        name: "CONSTELLATION",
        cost: 0,
        card_type: CardType::Skill,
        target_type: TargetType::Self_,
        rarity: CardRarity::Uncommon,
        base_damage: 0,
        base_block: 9,
        keywords: CardKeywords::NONE,
        ..CardSpec::base()
    }
}

#[allow(clippy::unnecessary_wraps, dead_code)]
pub(crate) fn upgrade() -> Option<CardUpgradeDelta> {
    // Block 9 -> 12 — the row lives in `card_upgrades_generated`.
    None
}
