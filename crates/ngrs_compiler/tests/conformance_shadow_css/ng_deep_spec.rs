//! 1:1 port of `@angular/compiler/test/shadow_css/ng_deep_spec.ts`

use crate::utils::{expect_equal_css, shim, shim_with_host};

mod shadow_css_ng_deep {
    use super::*;

    #[test]
    fn should_handle_deep() {
        let css = shim("x /deep/ y {}", "contenta");
        expect_equal_css(&css, "x[contenta] y {}");
    }

    #[test]
    fn should_handle_triple_gt() {
        let css = shim("x >>> y {}", "contenta");
        expect_equal_css(&css, "x[contenta] y {}");
    }

    #[test]
    fn should_handle_ng_deep() {
        let css = "::ng-deep y {}";
        expect_equal_css(&shim(css, "contenta"), "y {}");
        let css = "x ::ng-deep y {}";
        expect_equal_css(&shim(css, "contenta"), "x[contenta] y {}");
        let css = ":host > ::ng-deep .x {}";
        expect_equal_css(&shim_with_host(css, "contenta", "h"), "[h] > .x {}");
        let css = ":host ::ng-deep > .x {}";
        expect_equal_css(&shim_with_host(css, "contenta", "h"), "[h] > .x {}");
        let css = ":host > ::ng-deep > .x {}";
        expect_equal_css(&shim_with_host(css, "contenta", "h"), "[h] > > .x {}");
    }
}
