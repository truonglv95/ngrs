//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/entry_point/test/reference_graph_spec.ts`.

use ngrs_ngtsc::entry_point::ReferenceGraph;
use pretty_assertions::assert_eq;

fn setup_graph() -> ReferenceGraph<&'static str> {
    let mut graph = ReferenceGraph::new();
    graph.add("origin", "alpha");
    graph.add("alpha", "beta");
    graph.add("beta", "gamma");
    graph
}

fn refs<'a>(graph: &ReferenceGraph<&'a str>, target: &'a str) -> Vec<&'a str> {
    let mut v: Vec<&'a str> = graph.transitive_references_of(&target).into_iter().collect();
    v.sort_unstable();
    v
}

#[test]
fn should_track_a_simple_chain_of_references() {
    let graph = setup_graph();
    // origin -> alpha -> beta -> gamma
    assert_eq!(refs(&graph, "origin"), vec!["alpha", "beta", "gamma"]);
    assert_eq!(refs(&graph, "beta"), vec!["gamma"]);
}

#[test]
fn should_not_crash_on_a_cycle() {
    // origin -> alpha -> beta -> gamma
    //     ^---------------/
    let mut graph = setup_graph();
    graph.add("beta", "origin");
    assert_eq!(
        refs(&graph, "origin"),
        vec!["alpha", "beta", "gamma", "origin"]
    );
}

#[test]
fn should_report_a_path_between_two_nodes_in_the_graph() {
    //             ,------------------------\
    // origin -> alpha -> beta -> gamma -> delta
    //                      \----------------^
    let mut graph = setup_graph();
    graph.add("beta", "delta");
    graph.add("delta", "alpha");
    assert_eq!(
        graph.path_from(&"origin", &"gamma"),
        Some(vec!["origin", "alpha", "beta", "gamma"])
    );
    assert_eq!(
        graph.path_from(&"beta", &"alpha"),
        Some(vec!["beta", "delta", "alpha"])
    );
}

#[test]
fn should_not_report_a_path_that_doesnt_exist() {
    let graph = setup_graph();
    assert_eq!(graph.path_from(&"gamma", &"beta"), None);
}
