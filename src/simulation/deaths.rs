//! How creatures die, counted so that narration can name a cause.

use super::organism::Organism;
use serde::Serialize;

/// Infection load above which a creature that runs out of energy is said to have died of it.
const FATAL_INFECTION: f32 = 0.18;

/// Deaths since this world was opened, by cause.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct DeathTally {
    /// Killed by a bite.
    pub eaten: u32,
    /// Ran out of energy while neither old nor sick.
    pub starved: u32,
    /// The part of `starved` that lived mainly on sunlight.
    pub starved_producers: u32,
    /// Ran out of energy past their natural lifespan.
    pub aged: u32,
    /// Ran out of energy while carrying a heavy infection.
    pub sick: u32,
}

/// Why a creature died.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeathCause {
    Eaten,
    Aged,
    Sick,
    Starved,
    /// Swept away when the viewer pressed Bottleneck.
    Culled,
}

impl DeathCause {
    /// Why a creature that has run out of energy did so.
    pub(crate) fn of(dead: &Organism) -> Self {
        if dead.was_eaten() {
            Self::Eaten
        } else if dead.age > dead.max_age {
            Self::Aged
        } else if dead.infection > FATAL_INFECTION {
            Self::Sick
        } else {
            Self::Starved
        }
    }
}

impl DeathTally {
    pub(crate) fn count(&mut self, dead: &Organism, cause: DeathCause) {
        match cause {
            DeathCause::Eaten => self.eaten += 1,
            DeathCause::Aged => self.aged += 1,
            DeathCause::Sick => self.sick += 1,
            DeathCause::Starved => {
                self.starved += 1;
                self.starved_producers += u32::from(dead.is_producer());
            }
            DeathCause::Culled => {}
        }
    }
}
