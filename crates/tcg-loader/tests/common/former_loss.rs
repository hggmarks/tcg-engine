/// `line`, a `Debug` line, with the reason of a Loss by a win condition written as the id it was
/// before a Player could concede, `reason: WinConditionId("..")`, so that the Golden Snapshots of
/// the frozen rulesets stay byte for byte (ADR-0093). A concession is left as it is. Included by
/// `played.rs` and by the two test files that render their own snapshot.
pub fn former_loss(line: String) -> String {
    const NOW: &str = "reason: WinCondition(WinConditionId(";
    let mut parts = line.split(NOW);
    let mut former = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (id, after) = part.split_once("))").expect("the reason closes");
        former.push_str("reason: WinConditionId(");
        former.push_str(id);
        former.push(')');
        former.push_str(after);
    }
    former
}
