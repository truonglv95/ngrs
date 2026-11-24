//! Template animation syntax (`animate.enter` / `animate.leave`) detection.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/component/src/animations.ts`.

use ngrs_compiler::render3::r3_ast::{Element, Node, RecursiveVisitor, walk_element, walk_nodes};

const ANIMATE_ENTER: &str = "animate.enter";
const ANIMATE_LEAVE: &str = "animate.leave";

/// Result of [`analyze_template_for_animations`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AnimationsAnalysis {
    pub has_animations: bool,
}

/// Analyzes a component's template AST to determine if it uses `animate.enter` or
/// `animate.leave` attribute/input syntax.
///
/// Mirrors `analyzeTemplateForAnimations` in
/// `@angular/compiler-cli/src/ngtsc/annotations/component/src/animations.ts`.
pub fn analyze_template_for_animations(template: &[Node]) -> AnimationsAnalysis {
    let mut analyzer = AnimationsAnalyzer::default();
    walk_nodes(&mut analyzer, template);
    AnimationsAnalysis {
        has_animations: analyzer.has_animations,
    }
}

#[derive(Default)]
struct AnimationsAnalyzer {
    has_animations: bool,
}

impl RecursiveVisitor for AnimationsAnalyzer {
    fn visit_element(&mut self, element: &Element) {
        for attr in &element.attributes {
            if attr.name == ANIMATE_LEAVE || attr.name == ANIMATE_ENTER {
                self.has_animations = true;
            }
        }
        for input in &element.inputs {
            if input.name == ANIMATE_LEAVE || input.name == ANIMATE_ENTER {
                self.has_animations = true;
            }
        }
        walk_element(self, element);
    }
}
