//! The two letters by which the page tells one project from another (ADR-0025). They are given once, when the board
//! first sees the project, and no two have letters that look the same.

use std::collections::BTreeSet;

use rusqlite::{params, Transaction};

use crate::error::Result;

/// What the eye takes a letter for at the size of a mark: КК and KK are one pair to it.
fn look_of(letter: char) -> char {
    match letter {
        'А' => 'A',
        'В' => 'B',
        'С' => 'C',
        'Е' | 'Ё' => 'E',
        'Ґ' => 'Г',
        'Н' => 'H',
        'І' | 'Ї' | '1' => 'I',
        'Ј' => 'J',
        'Й' => 'И',
        'К' => 'K',
        'М' => 'M',
        'О' | '0' => 'O',
        'Р' => 'P',
        'Ѕ' => 'S',
        'Т' => 'T',
        'У' => 'Y',
        'Х' => 'X',
        'З' => '3',
        _ => letter,
    }
}

/// In capitals. `gardenShop` is two words, and `кав'ярня` is one.
fn words_of(name: &str) -> Vec<Vec<char>> {
    let mut words = vec![Vec::new()];
    let mut was_small = false;
    for letter in name.chars() {
        // Also a mark that stands behind its letter, as in the й of some file systems.
        if matches!(letter, '\'' | '’' | 'ʼ' | '`' | '\u{300}'..='\u{36f}') {
            continue;
        }
        if !letter.is_alphanumeric() || (was_small && letter.is_uppercase()) {
            words.push(Vec::new());
        }
        if letter.is_alphanumeric() {
            words
                .last_mut()
                .expect("there is one from the start")
                .extend(letter.to_uppercase().next());
        }
        was_small = letter.is_lowercase();
    }
    words.retain(|word| !word.is_empty());
    words
}

/// What a project can have, the best first: `Garden Shop` is GS, then GA, GR and on, and in the end a number.
fn pairs_of(name: &str) -> impl Iterator<Item = String> {
    let words = words_of(name);
    let first = words.first().map_or('?', |word| word[0]);
    let starts = words.iter().skip(1).map(|word| word[0]);
    let own = words
        .iter()
        .take(1)
        .flat_map(|word| word.iter().skip(1).copied());
    let others = words.iter().skip(1).flatten().copied();
    let seconds: Vec<char> = starts.chain(own).chain(others).collect();
    let pairs = seconds
        .into_iter()
        .map(move |second| format!("{first}{second}"));
    pairs
        .chain((2..10).map(move |n| format!("{first}{n}")))
        .chain((10..).map(|n: u32| n.to_string()))
}

/// Gives the project its place in the order and its letters, if the board hasn't seen it before. `name` is what is
/// known of it now: with a new name the letters stay.
pub(super) fn meet(tx: &Transaction, key: &str, name: &str) -> Result<()> {
    let is_known = "select exists(select 1 from projects where key = ?1)";
    if tx.query_row(is_known, [key], |r| r.get(0))? {
        return Ok(());
    }
    let mut stmt = tx.prepare("select letters from projects")?;
    let given = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let look = |letters: &str| letters.chars().map(look_of).collect::<String>();
    let given = given.map(|letters| Ok(look(&letters?)));
    let given: BTreeSet<String> = given.collect::<rusqlite::Result<_>>()?;
    let mut free = pairs_of(name).filter(|pair| !given.contains(&look(pair)));
    let letters = free.next().expect("the numbers go on");
    tx.execute(
        "insert into projects(key, seen, letters)
         values(?1, (select coalesce(max(seen) + 1, 0) from projects), ?2)",
        params![key, letters],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first(name: &str, many: usize) -> Vec<String> {
        pairs_of(name).take(many).collect()
    }

    #[test]
    fn the_letters_are_of_the_name_and_never_run_out() {
        for (name, pair) in [
            ("garden-shop", "GS"),
            ("gardenShop", "GS"),
            ("Квіткова крамниця", "КК"),
            ("Кав'ярня «Липа»", "КЛ"),
            ("b/shop", "BS"),
            ("Рецепти", "РЕ"),
            ("2024", "20"),
            ("x", "X2"),
            ("", "?2"),
            // й in two characters.
            ("Чаи\u{306}ник", "ЧА"),
        ] {
            assert_eq!(first(name, 1), [pair], "{name}");
        }
        assert_eq!(first("Garden Shop", 4), ["GS", "GA", "GR", "GD"]);
        let many = first("x", 200);
        assert_eq!(many.iter().collect::<BTreeSet<_>>().len(), many.len());
    }
}
