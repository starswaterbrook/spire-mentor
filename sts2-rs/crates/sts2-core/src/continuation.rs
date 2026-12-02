use crate::causal::{CausalError, CausalHash, CausalWriter};
use crate::{AutoPlayLoopCont, CombatState};

macro_rules! callback {
    ($name:ident, $arg:ty) => {
        #[derive(Clone, Copy, Debug)]
        pub struct $name {
            name: &'static str,
            function: fn(&mut CombatState, $arg),
        }

        impl $name {
            pub const fn new(name: &'static str, function: fn(&mut CombatState, $arg)) -> Self {
                Self { name, function }
            }

            pub fn call(self, state: &mut CombatState, arg: $arg) {
                (self.function)(state, arg);
            }

            pub fn definition(self) -> (usize, String) {
                (self.function as usize, self.name.into())
            }
        }

        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                self.name == other.name && self.function as usize == other.function as usize
            }
        }
        impl Eq for $name {}

        impl CausalHash for $name {
            fn causal_feed(&self, writer: &mut CausalWriter<'_>) -> Result<(), CausalError> {
                let Self { name, function } = self;
                writer.definition_named(name, *function as usize)
            }
        }
    };
}

callback!(AutoplayCallback, &AutoPlayLoopCont);
callback!(LoopCallback, u32);

pub fn core_definitions() -> Vec<(usize, String)> {
    vec![
        AutoplayCallback::new(
            "continuation/decisions_repeat",
            crate::decisions_repeat_resume,
        )
        .definition(),
        AutoplayCallback::new(
            "continuation/discarded_sly",
            crate::card_effects::resume_discarded_sly,
        )
        .definition(),
        AutoplayCallback::new(
            "continuation/imbued",
            crate::enchantment_hooks::imbued_resume,
        )
        .definition(),
    ]
}
