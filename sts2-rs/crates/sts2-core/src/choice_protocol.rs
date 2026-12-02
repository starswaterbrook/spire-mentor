#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, sts2env_derive::CausalHash)]
pub enum ParentRef {
    #[default]
    Setup,
    Command {
        ordinal: u64,
    },
    Choice {
        request: u64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, sts2env_derive::CausalHash)]
pub struct ChoiceFrame {
    pub request: u64,
    pub parent: ParentRef,
    pub ordered: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, sts2env_derive::CausalHash)]
pub struct ChoiceProtocol {
    pub parent: ParentRef,
    pub pending: Option<ChoiceFrame>,
    next_request: u64,
}

impl ChoiceProtocol {
    pub fn with_parent(parent: ParentRef) -> Self {
        Self {
            parent,
            ..Self::default()
        }
    }

    pub fn open(&mut self, ordered: bool) {
        self.next_request = self
            .next_request
            .checked_add(1)
            .expect("Choice ID exhausted");
        self.pending = Some(ChoiceFrame {
            request: self.next_request,
            parent: self.parent,
            ordered,
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceRoute {
    Combat,
    Run,
    Unavailable,
}

impl crate::PendingChoice {
    pub fn accepts_incremental(&self, selection: &[u8]) -> bool {
        if self.max_select <= 1 || selection.len() >= 2 {
            return self.accepts_atomic(selection);
        }
        if self.kind.route() != ChoiceRoute::Combat {
            return false;
        }
        if selection.is_empty() {
            return self.picked.len() >= usize::from(self.min_select)
                || (self.picked.is_empty() && self.can_skip);
        }
        self.picked.len() < usize::from(self.max_select)
            && usize::from(selection[0]) < self.options.len()
            && !self.picked.contains(&selection[0])
    }

    pub fn accepts_atomic(&self, selection: &[u8]) -> bool {
        self.kind.route() == ChoiceRoute::Combat
            && selection.len() <= usize::from(self.max_select)
            && (selection.len() >= usize::from(self.min_select)
                || (selection.is_empty() && self.can_skip))
            && selection.iter().enumerate().all(|(i, index)| {
                usize::from(*index) < self.options.len() && !selection[..i].contains(index)
            })
    }
}

impl crate::ChoiceKind {
    pub const fn route(self) -> ChoiceRoute {
        match self {
            Self::CardSelect | Self::PaelsToothStash => ChoiceRoute::Run,
            Self::ExhaustPile | Self::OrbSlot | Self::EnemyTarget => ChoiceRoute::Unavailable,
            Self::PutBack
            | Self::AddGeneratedToHand
            | Self::AddGeneratedRetainedToHand
            | Self::AddGeneratedFreeToHand
            | Self::UpgradeInHand
            | Self::AddFromDrawByType
            | Self::AddFromDiscardFree
            | Self::DiscardFromHand
            | Self::ExhaustFromHand
            | Self::DiscardFromHandAndDraw
            | Self::MakeFreeInHand
            | Self::MonsterCurseSelect
            | Self::AddFromDrawToHand
            | Self::ForegoneConclusionFromDraw
            | Self::AddFromDiscardToHand
            | Self::ApplyRetainInHand
            | Self::ApplySlyInHand
            | Self::ApplyEtherealInHand
            | Self::TransformInHandToMinionStrike
            | Self::TransformInHandToMinionSacrifice
            | Self::TransfigureCardInHand
            | Self::TransformDrawCardToSoul
            | Self::TransformDrawCardsToMinionDiveBomb
            | Self::CloneChosenCardNextTurn
            | Self::RetainAtTurnEnd
            | Self::AutoPlaySkillFromHand => ChoiceRoute::Combat,
        }
    }
}
