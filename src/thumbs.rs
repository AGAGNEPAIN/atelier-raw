//! L'ordre dans lequel les vignettes du bandeau sont faites. D'abord la petite
//! image que l'appareil a rangée dans chaque fichier, pour tout le dossier ;
//! puis les nettes, celles qui sont à l'écran avant les autres.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};

/// Au-delà, les vignettes nettes ne se font qu'en arrivant à l'écran.
const AHEAD: usize = 1500;

#[derive(Default)]
struct Jobs {
    quick: VecDeque<PathBuf>,
    /// Vues à l'écran : la dernière arrivée passe devant.
    wanted: Vec<PathBuf>,
    rest: VecDeque<PathBuf>,
    asked: HashSet<PathBuf>,
    taken: HashSet<PathBuf>,
}

impl Jobs {
    /// Le travail suivant ; vrai pour la petite image.
    fn take(&mut self) -> Option<(PathBuf, bool)> {
        if let Some(path) = self.quick.pop_front() {
            return Some((path, true));
        }
        loop {
            let path = self.wanted.pop().or_else(|| self.rest.pop_front())?;
            if self.taken.insert(path.clone()) {
                return Some((path, false));
            }
        }
    }
}

#[derive(Clone, Default)]
pub struct Queue(Arc<(Mutex<Jobs>, Condvar)>);

impl Queue {
    /// Un autre dossier : oublier le précédent et préparer celui-ci.
    pub fn reset(&self, files: &[PathBuf]) {
        let mut jobs = self.0.0.lock().unwrap();
        *jobs = Jobs { quick: files.iter().cloned().collect(), rest: files.iter().take(AHEAD).cloned().collect(), ..Default::default() };
        self.0.1.notify_all();
    }

    /// La vignette est à l'écran : à faire avant les autres.
    pub fn want(&self, path: &Path) {
        let mut jobs = self.0.0.lock().unwrap();
        if jobs.asked.insert(path.to_path_buf()) {
            jobs.wanted.push(path.to_path_buf());
            self.0.1.notify_one();
        }
    }

    /// Le fichier a changé : un autre pourrait reprendre son nom.
    pub fn forget(&self, path: &Path) {
        let mut jobs = self.0.0.lock().unwrap();
        jobs.asked.remove(path);
        jobs.taken.remove(path);
    }

    /// Attend le prochain travail.
    pub fn next(&self) -> (PathBuf, bool) {
        let mut jobs = self.0.0.lock().unwrap();
        loop {
            if let Some(job) = jobs.take() {
                return job;
            }
            jobs = self.0.1.wait(jobs).unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_pictures_first_then_what_is_on_screen() {
        let queue = Queue::default();
        let [a, b, c] = ["a", "b", "c"].map(PathBuf::from);
        queue.reset(&[a.clone(), b.clone(), c.clone()]);
        queue.want(&c);
        let order: Vec<_> = (0..6).map(|_| queue.next()).collect();
        assert_eq!(order, [(a.clone(), true), (b.clone(), true), (c.clone(), true), (c, false), (a, false), (b, false)]);
    }
}
