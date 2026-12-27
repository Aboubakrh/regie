//! Calcul des éléments qu'une routine hebdomadaire doit créer.
use chrono::{Datelike, Days, NaiveDate};
use serde_json::json;
use uuid::Uuid;

use super::{
    clock::Clock,
    entity::{Kind, Routine, RoutineTarget},
    record::Record,
};

/// Éléments dus cette semaine. L'identifiant dépend de la routine et de la
/// date : deux PC qui lancent la même routine produisent les mêmes éléments.
pub fn due_records(routine_id: &str, routine: &Routine, today: NaiveDate) -> Vec<Record> {
    let monday = today - Days::new(today.weekday().num_days_from_monday().into());
    let day = monday + Days::new((routine.weekday.clamp(1, 7) - 1).into());
    let started = routine.created_at.is_none_or(|c| c.date_naive() <= day);
    if !routine.active || !started || today < day {
        return Vec::new();
    }

    let namespace = Uuid::parse_str(routine_id).unwrap_or(Uuid::NAMESPACE_OID);
    let floor = Clock::floor();
    let total = routine.count.clamp(1, 10);
    (1..=total)
        .map(|n| {
            let id = Uuid::new_v5(&namespace, format!("{day}/{n}").as_bytes()).to_string();
            let title = if total == 1 {
                routine.title.clone()
            } else {
                format!("{} {n}/{total}", routine.title)
            };
            let created = json!(day.and_hms_opt(8, 0, 0).map(|d| d.and_utc()));
            let mut record = match routine.target {
                RoutineTarget::Content => Record::new(Kind::Content, id),
                RoutineTarget::Task => {
                    let mut r = Record::new(Kind::Task, id);
                    r.set("due", json!(day), &floor);
                    r
                }
            };
            record.set("title", json!(title), &floor);
            record.set("createdAt", created, &floor);
            record
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genere_au_bon_jour_avec_des_identifiants_stables() {
        let routine = Routine { title: "Idée".into(), weekday: 3, count: 3, ..Default::default() };
        let id = Uuid::now_v7().to_string();
        let tuesday = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        assert!(due_records(&id, &routine, tuesday).is_empty());
        let wednesday = due_records(&id, &routine, tuesday + Days::new(1));
        assert_eq!(wednesday.len(), 3);
        assert_eq!(wednesday, due_records(&id, &routine, tuesday + Days::new(3)));
    }
}
