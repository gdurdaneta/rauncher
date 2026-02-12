use fuzzy_matcher::skim::SkimMatcherV2;
use fuzzy_matcher::FuzzyMatcher;

use crate::desktop_entry::DesktopEntry;

/// Verifica si query es subsecuencia de name (ej: "ff" → "firefox").
fn matches_initials(name: &str, query: &str) -> bool {
    if query.is_empty() || name.is_empty() {
        return false;
    }
    let n: Vec<char> = name.chars().collect();
    let mut j = 0;
    for qc in query.chars() {
        let mut found = false;
        while j < n.len() {
            if n[j] == qc {
                j += 1;
                found = true;
                break;
            }
            j += 1;
        }
        if !found {
            return false;
        }
    }
    true
}

/// Resultado de búsqueda con puntuación.
#[derive(Debug, Clone)]
pub struct SearchResult {
    /// Índice en la lista original de entradas
    pub index: usize,
    /// Puntuación de coincidencia (mayor = mejor)
    pub score: i64,
}

/// Motor de búsqueda para entradas de escritorio.
/// Prioriza coincidencias por substring y usa fuzzy solo para queries cortas.
pub struct SearchEngine {
    matcher: SkimMatcherV2,
}

impl SearchEngine {
    pub fn new() -> Self {
        Self {
            matcher: SkimMatcherV2::default(),
        }
    }

    /// Busca entre las entradas y devuelve resultados ordenados por relevancia.
    /// Si la query está vacía, NO devuelve nada (estilo Spotlight).
    ///
    /// Estrategia:
    /// - Queries de 1-2 chars: prefijo del nombre (case-insensitive)
    /// - Queries de 3+ chars: substring en nombre/exec/keywords/categorías
    /// - Fuzzy solo como bonus de ranking, no como filtro principal
    pub fn search(
        &self,
        query: &str,
        entries: &[DesktopEntry],
        max_results: usize,
    ) -> Vec<SearchResult> {
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }

        let query_lower = query.to_lowercase();
        let is_short = query_lower.len() <= 2;

        let mut results: Vec<SearchResult> = entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| {
                let name_lower = entry.name.to_lowercase();

                let matches = if is_short {
                    // Query corta: prefijo O iniciales (ej: "ff" → Firefox)
                    name_lower.starts_with(&query_lower)
                        || matches_initials(&name_lower, &query_lower)
                        || matches_initials(&entry.exec.to_lowercase(), &query_lower)
                } else {
                    let exec_lower = entry.exec.to_lowercase();
                    let search_lower = entry.search_text().to_lowercase();

                    name_lower.contains(&query_lower)
                        || exec_lower.contains(&query_lower)
                        || search_lower.contains(&query_lower)
                        || matches_initials(&name_lower, &query_lower)
                };

                if !matches {
                    return None;
                }

                // Usar fuzzy score para RANKING (no para filtrar)
                let name_score = self
                    .matcher
                    .fuzzy_match(&entry.name, query)
                    .unwrap_or(0);

                // Bonus: coincidencia exacta al inicio del nombre
                let prefix_bonus: i64 = if name_lower.starts_with(&query_lower) {
                    200
                } else if name_lower.contains(&query_lower) {
                    100
                } else if matches_initials(&name_lower, &query_lower) {
                    150
                } else {
                    0
                };

                // Bonus: nombre exacto
                let exact_bonus: i64 = if name_lower == query_lower { 500 } else { 0 };

                let total_score = name_score + prefix_bonus + exact_bonus;

                Some(SearchResult {
                    index,
                    score: total_score,
                })
            })
            .collect();

        // Ordenar por puntuación descendente
        results.sort_by(|a, b| b.score.cmp(&a.score));

        // Limitar resultados
        results.truncate(max_results);

        results
    }
}
