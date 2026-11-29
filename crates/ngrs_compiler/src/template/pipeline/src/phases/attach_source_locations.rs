//! Port of `@angular/compiler/src/template/pipeline/src/phases/attach_source_locations.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/attach_source_locations.ts`

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::ComponentCompilationJob;

/// Locates all of the elements defined in a creation block and outputs an op
/// that will expose their definition location in the DOM.
pub fn attach_source_locations(job: &mut ComponentCompilationJob<'_>) {
    if !job.enable_debug_locations {
        return;
    }
    let Some(relative_template_path) = job.relative_template_path.clone() else {
        return;
    };

    for unit in job.views.values_mut() {
        let mut locations: Vec<ir::ElementSourceLocation> = Vec::new();

        for op in &unit.create {
            match op {
                ir::CreateOp::ElementStart(el) => {
                    let start = &el.start_source_span.start;
                    locations.push(ir::ElementSourceLocation {
                        target_slot: el.handle.clone(),
                        offset: start.offset,
                        line: start.line as usize,
                        column: start.col as usize,
                    });
                }
                ir::CreateOp::Element(el) => {
                    let start = &el.start_source_span.start;
                    locations.push(ir::ElementSourceLocation {
                        target_slot: el.handle.clone(),
                        offset: start.offset,
                        line: start.line as usize,
                        column: start.col as usize,
                    });
                }
                _ => {}
            }
        }

        if !locations.is_empty() {
            unit.create.push(ir::create_source_location_op(
                relative_template_path.clone(),
                locations,
            ));
        }
    }
}
