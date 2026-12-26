use std::collections::{BTreeMap, BTreeSet};

use vita_config::TaskConfig;

use crate::error::TaskError;

pub fn build_execution_waves(
    tasks: &BTreeMap<String, TaskConfig>,
    target: &str,
) -> Result<Vec<Vec<String>>, TaskError> {
    if !tasks.contains_key(target) {
        return Err(TaskError::UnknownTask(target.to_string()));
    }

    let mut reachable = BTreeSet::new();
    let mut visiting = BTreeSet::new();
    collect_subgraph(tasks, target, &mut visiting, &mut reachable)?;

    let mut remaining_deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for name in &reachable {
        let deps: BTreeSet<String> = tasks[name].depends().iter().cloned().collect();
        for dep in &deps {
            dependents
                .entry(dep.clone())
                .or_default()
                .push(name.clone());
        }
        remaining_deps.insert(name.clone(), deps);
    }

    let mut waves = Vec::new();
    let mut scheduled = 0usize;

    while scheduled < reachable.len() {
        let mut ready: Vec<String> = remaining_deps
            .iter()
            .filter(|(_, deps)| deps.is_empty())
            .map(|(name, _)| name.clone())
            .collect();

        if ready.is_empty() {
            let stuck = remaining_deps
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| target.to_string());
            return Err(TaskError::CyclicDependency(stuck));
        }

        ready.sort();
        for done in &ready {
            remaining_deps.remove(done);
            if let Some(children) = dependents.get(done) {
                for child in children {
                    if let Some(child_deps) = remaining_deps.get_mut(child) {
                        child_deps.remove(done);
                    }
                }
            }
        }

        scheduled += ready.len();
        waves.push(ready);
    }

    Ok(waves)
}

fn collect_subgraph(
    tasks: &BTreeMap<String, TaskConfig>,
    current: &str,
    visiting: &mut BTreeSet<String>,
    reachable: &mut BTreeSet<String>,
) -> Result<(), TaskError> {
    if reachable.contains(current) {
        return Ok(());
    }
    if !visiting.insert(current.to_string()) {
        return Err(TaskError::CyclicDependency(current.to_string()));
    }

    let task = tasks
        .get(current)
        .ok_or_else(|| TaskError::UnknownTask(current.to_string()))?;

    for dep in task.depends() {
        if !tasks.contains_key(dep) {
            return Err(TaskError::MissingDependency {
                task: current.to_string(),
                dependency: dep.clone(),
            });
        }
        collect_subgraph(tasks, dep, visiting, reachable)?;
    }

    visiting.remove(current);
    reachable.insert(current.to_string());
    Ok(())
}

#[cfg(test)]
mod tests {
    use vita_config::DetailedTaskConfig;

    use super::*;

    fn detailed(run: &str, depends: &[&str]) -> TaskConfig {
        TaskConfig::Detailed(DetailedTaskConfig {
            run: run.to_string(),
            depends: depends.iter().map(|s| (*s).to_string()).collect(),
            ..DetailedTaskConfig::default()
        })
    }

    #[test]
    fn groups_independent_dependencies_into_parallel_waves() {
        let tasks = BTreeMap::from([
            ("fmt".to_string(), detailed("echo fmt", &[])),
            ("lint".to_string(), detailed("echo lint", &[])),
            ("test".to_string(), detailed("echo test", &["fmt", "lint"])),
            ("build".to_string(), detailed("echo build", &["test"])),
        ]);

        let waves = build_execution_waves(&tasks, "build").expect("build waves");
        assert_eq!(
            waves,
            vec![
                vec!["fmt".to_string(), "lint".to_string()],
                vec!["test".to_string()],
                vec!["build".to_string()],
            ]
        );
    }

    #[test]
    fn rejects_cycles() {
        let tasks = BTreeMap::from([
            ("a".to_string(), detailed("echo a", &["b"])),
            ("b".to_string(), detailed("echo b", &["a"])),
        ]);

        assert!(matches!(
            build_execution_waves(&tasks, "a"),
            Err(TaskError::CyclicDependency(_))
        ));
    }
}
