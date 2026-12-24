//! A generated level has no dependency on the host's profile. Its ordinary
//! level path carries a canonical versioned recipe, usable on a cold machine.
// SPDX-License-Identifier: Apache-2.0

use super::{
    field::Settings,
    random::{mix64, Random},
};
use std::sync::Mutex;

/// Selection belongs to the lobby, never the replay or the loading client.
/// Keep an entire shuffled set of landscapes and avoid repeating an arena
/// centrepiece when two fields are picked in succession.
#[derive(Default)]
struct Rotation {
    deck: Vec<u8>,
    last_land: Option<u8>,
    last_field: Option<usize>,
}

impl Rotation {
    fn landscape(&mut self, seed: u64) -> u8 {
        if self.deck.is_empty() {
            self.deck.extend(0..9);
            let mut r = Random::new(seed, super::random::SHAPE);
            for i in (1..self.deck.len()).rev() {
                self.deck.swap(i, r.index(i + 1));
            }
            if self.deck.last() == self.last_land.as_ref() {
                self.deck.swap(0, 8);
            }
        }
        let form = self.deck.pop().unwrap();
        self.last_land = Some(form);
        form
    }
    fn select(&mut self, card: &str, mut request: Request) -> Result<Request, String> {
        match request.layout {
            Layout::Landscape(_) if card == "@generate:land" => {
                request.layout = Layout::Landscape(self.landscape(request.seed));
            }
            Layout::Field {
                fighters,
                sides,
                duel,
                ..
            } => {
                let s = Settings {
                    seed: request.seed,
                    fighters,
                    sides,
                    duel,
                };
                let (seed, centre) = super::field::select(s, self.last_field)?;
                request.seed = seed;
                self.last_field = Some(centre);
            }
            _ => {}
        }
        Ok(request)
    }
}
static ROTATION: Mutex<Rotation> = Mutex::new(Rotation {
    deck: Vec::new(),
    last_land: None,
    last_field: None,
});

pub(super) const LEVEL: &str = "Data/Levels/_gen/";
pub(super) const TERRAIN: &str = "Data/Textures/Terrain/_gen/";
const VERSION: &str = "v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    Field {
        arena: bool,
        fighters: u8,
        sides: u8,
        duel: bool,
    },
    Landscape(u8),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    layout: Layout,
    seed: u64,
}

impl Request {
    /// Entropy belongs strictly to the lobby. Generating or reloading a
    /// selected map must never advance the simulation RNG.
    pub fn new(card: &str, seed: u64, players: u8, teams: u8) -> Result<Self, String> {
        let fighters = players.clamp(2, 8);
        let layout = match card {
            "@generate:arena" | "@generate:field" => Layout::Field {
                arena: card == "@generate:arena",
                fighters,
                sides: if (2..=4).contains(&teams) && teams <= fighters {
                    teams
                } else {
                    0
                },
                duel: false,
            },
            "@generate:land" => Layout::Landscape((mix64(seed) % 9) as u8),
            path => match path.strip_prefix("@generate:land").map(str::as_bytes) {
                Some(&[form @ b'0'..=b'8']) => Layout::Landscape(form - b'0'),
                _ => return Err("Unknown generated map".into()),
            },
        };
        Ok(Self { layout, seed })
    }
    /// The next arena is a pure function of the one that just finished.
    /// Independent peers, saved matches and replay seeks do not consult
    /// wall time or the lobby's deck of maps at this transition.
    pub fn following(path: &str) -> Result<Self, String> {
        let (request, _) = path
            .strip_prefix(LEVEL)
            .and_then(|s| s.strip_suffix(".xml"))
            .and_then(Self::parse)
            .ok_or("Expected a generated arena")?;
        let Layout::Field {
            arena: true,
            fighters,
            sides,
            duel,
        } = request.layout
        else {
            return Err("Only arena matches can advance to another field".into());
        };
        let mut settings = Settings {
            seed: request.seed,
            fighters,
            sides,
            duel,
        };
        let (_, centre) = super::field::select(settings, None)?;
        settings.seed = mix64(request.seed);
        let (seed, _) = super::field::select(settings, Some(centre))?;
        Ok(Self { seed, ..request })
    }
    pub fn fresh(card: &str, players: u8, teams: u8) -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let request = Self::new(card, mix64(nanos as u64), players, teams)?;
        ROTATION
            .lock()
            .map_err(|_| "Map selection interrupted")?
            .select(card, request)
    }
    // Only the host selecting a new landscape can advance the seed. Rebuilds
    // must reproduce exactly the seed and form that passed the checks.
    pub(super) fn next_candidate(self) -> Option<Self> {
        if matches!(self.layout, Layout::Landscape(_)) {
            Some(Self {
                seed: mix64(self.seed),
                ..self
            })
        } else {
            None
        }
    }
    pub(super) fn base(self) -> String {
        let shape = match self.layout {
            Layout::Field {
                arena,
                fighters,
                sides,
                duel,
            } => format!(
                "{}{fighters}{sides}{}",
                if arena { 'a' } else { 'f' },
                u8::from(duel)
            ),
            Layout::Landscape(form) => format!("l{form}"),
        };
        format!("{VERSION}_{shape}_{:016x}", self.seed)
    }
    pub(super) fn parse(stem: &str) -> Option<(Self, u64)> {
        let mut fields = stem.split('_');
        if fields.next()? != VERSION {
            return None;
        }
        let layout = match fields.next()?.as_bytes() {
            &[kind @ (b'a' | b'f'), count @ b'2'..=b'8', sides @ (b'0' | b'2'..=b'4'), duel @ (b'0' | b'1')]
                if sides <= count =>
            {
                Layout::Field {
                    arena: kind == b'a',
                    fighters: count - b'0',
                    sides: sides - b'0',
                    duel: duel == b'1',
                }
            }
            &[b'l', form @ b'0'..=b'8'] => Layout::Landscape(form - b'0'),
            _ => return None,
        };
        let hex = |s: &str| {
            if s.len() != 16
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return None;
            }
            u64::from_str_radix(s, 16).ok()
        };
        let seed = hex(fields.next()?)?;
        let tag = hex(fields.next()?)?;
        if fields.next().is_some() {
            return None;
        }
        Some((Self { layout, seed }, tag))
    }
    pub(super) fn generate(
        self,
        base: &str,
        forest: &super::forest::Forest,
    ) -> Result<super::output::Generated, String> {
        match self.layout {
            Layout::Field {
                arena,
                fighters,
                sides,
                duel,
            } => super::field::generate(
                Settings {
                    seed: self.seed,
                    fighters,
                    sides,
                    duel,
                },
                base,
                arena,
                forest,
            ),
            Layout::Landscape(form) => super::land::generate(self.seed, form, base, forest),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn landscape_rotation_draws_every_form_once_before_repeating() {
        let mut rotation = Rotation::default();
        let mut last = None;
        for round in 0..50 {
            let mut seen = [false; 9];
            for i in 0..9 {
                let form = rotation.landscape(i + round * 9);
                assert!(!seen[form as usize]);
                assert_ne!(last, Some(form));
                last = Some(form);
                seen[form as usize] = true;
            }
        }
    }
    #[test]
    fn continuing_an_arena_is_independent_of_lobby_history() {
        let level = "Data/Levels/_gen/v1_a420_0000000000000002_1111111111111111.xml";
        let next = Request::following(level).unwrap();
        let _ = Request::fresh("@generate:arena", 2, 0).unwrap();
        assert_eq!(Request::following(level).unwrap(), next);
        assert!(next.base().starts_with("v1_a420_"));
        assert_ne!(next.seed, 2);
        assert!(Request::following(&level.replace("a42", "f42")).is_err());
        assert!(Request::following(&level.replace("a420", "l0")).is_err());
    }
    #[test]
    fn recipe_is_canonical_and_bounded() {
        for card in [
            "@generate:arena",
            "@generate:field",
            "@generate:land",
            "@generate:land0",
            "@generate:land8",
        ] {
            for players in [0, 2, 5, 255] {
                let request = Request::new(card, u64::MAX, players, 4).unwrap();
                let stem = format!("{}_{:016x}", request.base(), 255);
                assert_eq!(Request::parse(&stem), Some((request, 255)));
                for bad in [
                    stem.to_uppercase(),
                    format!("{stem}_extra"),
                    format!("../{stem}"),
                    stem.replace("v1", "v0"),
                    stem.replace("ff", "-f"),
                ] {
                    assert_eq!(Request::parse(&bad), None);
                }
            }
        }
        assert!(Request::new("@generate:land9", 0, 1, 1).is_err());
        assert!(Request::parse("v1_f240_0000000000000001_aaaaaaaaaaaaaaaa").is_none());
    }
}
