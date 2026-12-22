//! Les juges à plusieurs films rejoués en parallèle (2026-12-07 : la batterie complète passait
//! 6 minutes dans un seul test, trois films l'un après l'autre sur un seul cœur).
//!
//! Image : trois correcteurs qui relisent chacun un chapitre en même temps, au lieu d'un seul
//! qui les relit à la suite ; à la fin, on additionne leurs notes.
//!
//! En C++ : `std::thread` et `join`, mais `std::thread::scope` garantit à la compilation que les
//! fils finissent avant que les données empruntées (la ROM) ne disparaissent.

/// Rejoue `one(film)` pour chaque film sur son propre fil et additionne les bilans (comparées,
/// écarts, non jugées) dans l'ordre des films ; `None` dès qu'un film manque. Un fil qui
/// échoue (une affirmation fausse) fait échouer le test.
pub(crate) fn films<M: Send>(
    count: usize,
    one: impl Fn(usize) -> Option<(usize, Vec<M>, usize)> + Sync,
) -> Option<(usize, Vec<M>, usize)> {
    let parts: Vec<_> = std::thread::scope(|scope| {
        let one = &one;
        let threads: Vec<_> = (0..count)
            .map(|film| scope.spawn(move || one(film)))
            .collect();
        threads
            .into_iter()
            .map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    let mut total = (0, Vec::new(), 0);
    for part in parts {
        let (compared, bad, skipped) = part?;
        total.0 += compared;
        total.1.extend(bad);
        total.2 += skipped;
    }
    Some(total)
}

/// `first` et `second` en même temps (un juge et son témoin) ; le second sur un autre fil.
pub(crate) fn both<A: Send, B: Send>(
    first: impl FnOnce() -> A,
    second: impl FnOnce() -> B + Send,
) -> (A, B) {
    std::thread::scope(|scope| {
        let other = scope.spawn(second);
        let a = first();
        let b = other
            .join()
            .unwrap_or_else(|e| std::panic::resume_unwind(e));
        (a, b)
    })
}
