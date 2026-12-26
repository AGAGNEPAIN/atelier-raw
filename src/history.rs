//! Annuler et rétablir : des états successifs, gardés en mémoire.

const DEPTH: usize = 200;

pub struct History<T> {
    last: T,
    past: Vec<T>,
    future: Vec<T>,
}

impl<T: Clone + PartialEq> History<T> {
    /// Part d'un état déjà là : l'annuler ne doit pas l'effacer.
    pub fn starting_at(state: T) -> Self {
        History { last: state, past: Vec::new(), future: Vec::new() }
    }

    /// Retient `now` comme nouvelle étape s'il diffère du dernier état connu.
    pub fn record(&mut self, now: &T) {
        if *now != self.last {
            self.past.push(std::mem::replace(&mut self.last, now.clone()));
            self.future.clear();
            if self.past.len() > DEPTH {
                self.past.remove(0);
            }
        }
    }

    pub fn undo(&mut self) -> Option<T> {
        let state = self.past.pop()?;
        self.future.push(std::mem::replace(&mut self.last, state.clone()));
        Some(state)
    }

    pub fn redo(&mut self) -> Option<T> {
        let state = self.future.pop()?;
        self.past.push(std::mem::replace(&mut self.last, state.clone()));
        Some(state)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_back_and_forth() {
        let mut h = History::starting_at(5u32);
        h.record(&5);
        assert!(!h.can_undo());
        let mut h = History::<u32>::starting_at(0);
        h.record(&1);
        h.record(&1);
        h.record(&2);
        assert_eq!((h.undo(), h.undo(), h.undo()), (Some(1), Some(0), None));
        assert_eq!(h.redo(), Some(1));
        // Une nouvelle modification efface ce qui pouvait être rétabli.
        h.record(&7);
        assert!(!h.can_redo());
        assert_eq!(h.undo(), Some(1));
    }
}
