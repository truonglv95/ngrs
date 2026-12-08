use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ngrs_ngtsc::core::DEFAULT_ANGULAR_CORE_DTS;
use ngrs_ngtsc::file_system::{OsFileSystem, set_global_file_system};
use ngrs_ngtsc::lint::{LintOptions, lint_project};
use ngrs_ngtsc::migrate::{MigrateOptions, migrate_project};

fn create_temp_workspace(prefix: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ngrs_{prefix}_{stamp}"));
    fs::create_dir_all(dir.join("src/app")).unwrap();
    fs::create_dir_all(dir.join("node_modules/@angular/core")).unwrap();
    fs::write(
        dir.join("node_modules/@angular/core/index.d.ts"),
        DEFAULT_ANGULAR_CORE_DTS,
    )
    .unwrap();
    fs::write(
        dir.join("node_modules/@angular/core/package.json"),
        r#"{"name":"@angular/core","version":"21.0.0","typings":"./index.d.ts"}"#,
    )
    .unwrap();
    fs::write(
        dir.join("tsconfig.json"),
        r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true,
    "strict": true
  },
  "angularCompilerOptions": {
    "strictTemplates": true
  },
  "include": ["src/**/*.ts"]
}"#,
    )
    .unwrap();
    dir
}

#[test]
fn rust_linter_detects_component_and_template_a11y_rules_and_applies_fixes() {
    set_global_file_system(Arc::new(OsFileSystem::new()));
    let ws = create_temp_workspace("lint_suite");

    fs::write(
        ws.join("src/app/badge.component.ts"),
        r"import { Component } from '@angular/core';

@Component({
  selector: 'app-badge',
  standalone: true,
  template: `<span>Badge</span>`
})
export class BadgeComponent {}
",
    )
    .unwrap();

    fs::write(
        ws.join("src/app/bad.service.ts"),
        r"import { Injectable } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class BadService {
  ngOnInit() {}
}
",
    )
    .unwrap();

    fs::write(
        ws.join("src/app/card.component.html"),
        r#"<div (click)="select()">
  <img src="/hero.png">
  <button></button>
  <label>Email</label>
  <p *ngIf="visible">Legacy If</p>
  <app-badge></app-badge>
</div>
"#,
    )
    .unwrap();

    fs::write(
        ws.join("src/app/card.component.ts"),
        r"import { Component, EventEmitter, Output } from '@angular/core';
import { BadgeComponent } from './badge.component';

@Component({
  selector: 'app-card',
  standalone: true,
  imports: [BadgeComponent],
  templateUrl: './card.component.html'
})
export class CardComponent {
  visible = true;
  @Output() click = new EventEmitter<void>();
  ngOnInit() {}
  select() {}
}
",
    )
    .unwrap();

    let report = lint_project(&LintOptions {
        workspace_root: ws.clone(),
        project_tsconfig: None,
        fix: false,
        max_warnings: None,
        format: "json".to_owned(),
        rule_overrides: HashMap::new(),
    });

    let rules: Vec<&str> = report.diagnostics.iter().map(|d| d.rule.as_str()).collect();
    assert!(rules.contains(&"@angular-eslint/prefer-on-push-component-change-detection"));
    assert!(rules.contains(&"@angular-eslint/contextual-lifecycle"));
    assert!(rules.contains(&"@angular-eslint/no-empty-lifecycle-method"));
    assert!(rules.contains(&"@angular-eslint/no-output-native"));
    assert!(rules.contains(&"@angular-eslint/template/prefer-control-flow"));
    assert!(rules.contains(&"@angular-eslint/template/prefer-self-closing-tags"));
    assert!(rules.contains(&"@angular-eslint/template/alt-text"));
    assert!(rules.contains(&"@angular-eslint/template/elements-content"));
    assert!(rules.contains(&"@angular-eslint/template/click-events-have-key-events"));
    assert!(rules.contains(&"@angular-eslint/template/label-has-associated-control"));

    // Run `--fix` and verify OnPush, empty ngOnInit removal, and `<app-badge />`!
    let fix_report = lint_project(&LintOptions {
        workspace_root: ws.clone(),
        project_tsconfig: None,
        fix: true,
        max_warnings: None,
        format: "json".to_owned(),
        rule_overrides: HashMap::new(),
    });
    assert!(!fix_report.fixed_files.is_empty());

    let fixed_ts = fs::read_to_string(ws.join("src/app/card.component.ts")).unwrap();
    assert!(
        fixed_ts.contains("ChangeDetectionStrategy.OnPush"),
        "expected OnPush auto-fix in:\n{fixed_ts}"
    );
    assert!(
        !fixed_ts.contains("ngOnInit() {}"),
        "expected empty lifecycle removal in:\n{fixed_ts}"
    );

    let fixed_html = fs::read_to_string(ws.join("src/app/card.component.html")).unwrap();
    assert!(
        fixed_html.contains("<app-badge />"),
        "expected self-closing tag auto-fix in:\n{fixed_html}"
    );

    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn rust_migrator_rewrites_signal_inputs_queries_inject_and_control_flow() {
    set_global_file_system(Arc::new(OsFileSystem::new()));
    let ws = create_temp_workspace("migrate_suite");

    fs::write(
        ws.join("src/app/api.service.ts"),
        r"import { Injectable } from '@angular/core';
export class HttpClient {}

@Injectable({ providedIn: 'root' })
export class ApiService {
  constructor(private http: HttpClient) {}
}
",
    )
    .unwrap();

    fs::write(
        ws.join("src/app/profile.component.html"),
        r#"<div *ngIf="active">
  <h3>{{ title }}</h3>
</div>
<ul>
  <li *ngFor="let tag of tags; index as idx">{{ idx }}: {{ tag }}</li>
</ul>
"#,
    )
    .unwrap();

    fs::write(
        ws.join("src/app/profile.component.ts"),
        r"import { Component, ElementRef, Input, ViewChild } from '@angular/core';

@Component({
  selector: 'app-profile',
  standalone: true,
  templateUrl: './profile.component.html'
})
export class ProfileComponent {
  @Input({ required: true }) title!: string;
  @Input() active = true;
  @ViewChild('box') boxEl?: ElementRef;
  tags = ['rust', 'angular'];

  summary(): string {
    return this.title.toUpperCase();
  }
}
",
    )
    .unwrap();

    let report = migrate_project(&MigrateOptions {
        workspace_root: ws.clone(),
        project_tsconfig: None,
        schematic: "all".to_owned(),
        dry_run: false,
        force: false,
        format: "json".to_owned(),
    });
    assert!(report.total_edits >= 5, "expected multiple edits, got: {report:#?}");

    let migrated_svc = fs::read_to_string(ws.join("src/app/api.service.ts")).unwrap();
    assert!(
        migrated_svc.contains("private readonly http = inject(HttpClient);"),
        "expected inject() migration in:\n{migrated_svc}"
    );

    let migrated_ts = fs::read_to_string(ws.join("src/app/profile.component.ts")).unwrap();
    assert!(
        migrated_ts.contains("readonly title = input.required<string>();"),
        "expected input.required<string>() in:\n{migrated_ts}"
    );
    assert!(
        migrated_ts.contains("readonly boxEl = viewChild<ElementRef>('box');"),
        "expected viewChild<ElementRef>('box') in:\n{migrated_ts}"
    );
    assert!(
        migrated_ts.contains("this.title().toUpperCase()"),
        "expected this.title() call in:\n{migrated_ts}"
    );

    let migrated_html = fs::read_to_string(ws.join("src/app/profile.component.html")).unwrap();
    assert!(
        migrated_html.contains("{{ title() }}"),
        "expected signal template call {{ title() }} in:\n{migrated_html}"
    );
    assert!(
        migrated_html.contains("@if (active())") || migrated_html.contains("@if (active)"),
        "expected @if control flow in:\n{migrated_html}"
    );
    assert!(
        migrated_html.contains("@for (tag of tags; track tag; let idx = $index)"),
        "expected @for control flow in:\n{migrated_html}"
    );

    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn rust_migrator_rewrites_signal_outputs_and_standalone_ngmodules_and_lint_fixes_unused_imports() {
    set_global_file_system(Arc::new(OsFileSystem::new()));
    let ws = create_temp_workspace("migrate_outputs_standalone");

    fs::write(
        ws.join("src/app/chip.component.ts"),
        r"import { Component } from '@angular/core';

@Component({
  selector: 'app-chip',
  standalone: false,
  template: `<span>Chip</span>`
})
export class ChipComponent {}
",
    )
    .unwrap();

    fs::write(
        ws.join("src/app/unused-tag.component.ts"),
        r"import { Component } from '@angular/core';

@Component({
  selector: 'app-unused-tag',
  standalone: false,
  template: `<span>Unused</span>`
})
export class UnusedTagComponent {}
",
    )
    .unwrap();

    fs::write(
        ws.join("src/app/panel.component.ts"),
        r"import { Component, EventEmitter, Output } from '@angular/core';

@Component({
  selector: 'app-panel',
  standalone: false,
  template: `<div><app-chip></app-chip></div>`
})
export class PanelComponent {
  @Output() saved = new EventEmitter<string>();
  @Output('panelClosed') protected closed = new EventEmitter<void>();
}
",
    )
    .unwrap();

    fs::write(
        ws.join("src/app/app.module.ts"),
        r"import { NgModule } from '@angular/core';
import { ChipComponent } from './chip.component';
import { UnusedTagComponent } from './unused-tag.component';
import { PanelComponent } from './panel.component';

@NgModule({
  declarations: [ChipComponent, UnusedTagComponent, PanelComponent],
  exports: [PanelComponent]
})
export class AppModule {}
",
    )
    .unwrap();

    // 1. Run `standalone` migration
    let standalone_rep = migrate_project(&MigrateOptions {
        workspace_root: ws.clone(),
        project_tsconfig: None,
        schematic: "standalone".to_owned(),
        dry_run: false,
        force: false,
        format: "json".to_owned(),
    });
    assert!(standalone_rep.total_edits >= 4, "got: {standalone_rep:#?}");

    let panel_after_standalone = fs::read_to_string(ws.join("src/app/panel.component.ts")).unwrap();
    assert!(
        panel_after_standalone.contains("standalone: true"),
        "expected standalone: true in:\n{panel_after_standalone}"
    );
    assert!(
        panel_after_standalone.contains("imports: [ChipComponent]"),
        "expected used sibling ChipComponent (and NOT UnusedTagComponent) imported into PanelComponent:\n{panel_after_standalone}"
    );
    assert!(
        panel_after_standalone.contains("import { ChipComponent } from './chip.component';"),
        "expected ES import for ChipComponent:\n{panel_after_standalone}"
    );

    let mod_after_standalone = fs::read_to_string(ws.join("src/app/app.module.ts")).unwrap();
    assert!(
        mod_after_standalone.contains("declarations: []"),
        "expected cleared declarations in AppModule:\n{mod_after_standalone}"
    );
    assert!(
        mod_after_standalone.contains("imports: [ChipComponent, UnusedTagComponent, PanelComponent]"),
        "expected migrated declarations moved to AppModule.imports:\n{mod_after_standalone}"
    );

    // 2. Run `signal-outputs` migration
    let out_rep = migrate_project(&MigrateOptions {
        workspace_root: ws.clone(),
        project_tsconfig: None,
        schematic: "signal-outputs".to_owned(),
        dry_run: false,
        force: false,
        format: "json".to_owned(),
    });
    assert!(out_rep.total_edits >= 2, "got: {out_rep:#?}");

    let panel_after_outputs = fs::read_to_string(ws.join("src/app/panel.component.ts")).unwrap();
    assert!(
        panel_after_outputs.contains("readonly saved = output<string>();"),
        "expected output<string>() in:\n{panel_after_outputs}"
    );
    assert!(
        panel_after_outputs.contains("protected readonly closed = output<void>({ alias: 'panelClosed' });"),
        "expected aliased output<void>({{ alias: 'panelClosed' }}) in:\n{panel_after_outputs}"
    );

    // 3. Verify `unused-standalone-imports` `--fix` + `eslint-disable-next-line`
    fs::write(
        ws.join("src/app/host.component.ts"),
        r#"import { ChangeDetectionStrategy, Component } from '@angular/core';
import { ChipComponent } from './chip.component';
import { UnusedTagComponent } from './unused-tag.component';

@Component({
  selector: 'app-host',
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [ChipComponent, UnusedTagComponent],
  // eslint-disable-next-line @angular-eslint/template/alt-text
  template: `<img src="/suppressed.png"><app-chip />`
})
export class HostComponent {}
"#,
    )
    .unwrap();

    let lint_rep = lint_project(&LintOptions {
        workspace_root: ws.clone(),
        project_tsconfig: None,
        fix: true,
        max_warnings: None,
        format: "json".to_owned(),
        rule_overrides: HashMap::new(),
    });
    // `alt-text` on `<img src="/suppressed.png">` was suppressed via `eslint-disable-next-line`!
    assert!(
        !lint_rep
            .diagnostics
            .iter()
            .any(|d| d.file.ends_with("host.component.ts") && d.rule.contains("alt-text")),
        "expected alt-text to be suppressed by eslint-disable, got: {:#?}",
        lint_rep.diagnostics
    );

    let host_fixed = fs::read_to_string(ws.join("src/app/host.component.ts")).unwrap();
    assert!(
        host_fixed.contains("imports: [ChipComponent]"),
        "expected UnusedTagComponent removed from imports array:\n{host_fixed}"
    );
    assert!(
        !host_fixed.contains("import { UnusedTagComponent }"),
        "expected unused ES import pruned:\n{host_fixed}"
    );

    let _ = fs::remove_dir_all(&ws);
}

#[test]
fn rust_formatter_and_karma_jasmine_unit_test_migrator_work_end_to_end() {
    use ngrs_ngtsc::fmt::{FormatOptions, format_angular_file, format_angular_template};

    // 1. Verify `ngrs fmt` formatting on standalone HTML + modern control flow + `<pre>` + multi-attrs
    let messy_html = r#"@let   greeting = 'Hello' ;
@if(isLoggedIn){
<div class="card" [title]="greeting" (click)="onOpen($event)" data-role="banner" data-testid="hero-panel" aria-label="Primary dashboard banner">
<h1>  {{ greeting }}   </h1>
</div>
}@else{
<pre>  keep   exact
   spacing  </pre>
}
@for(item of items;track item.id){
<span>{{ item.name }}</span>
}@empty{
<!--empty list-->
<p>None</p>
}"#;
    let fmt_res = format_angular_template(messy_html, &FormatOptions::default());
    assert!(fmt_res.changed);
    assert!(fmt_res.formatted.contains("@let greeting = 'Hello';\n"));
    assert!(fmt_res.formatted.contains("@if (isLoggedIn) {\n"));
    assert!(fmt_res.formatted.contains("} @else {\n"));
    assert!(fmt_res.formatted.contains("@for (item of items; track item.id) {\n  <span>{{ item.name }}</span>\n} @empty {\n  <!-- empty list -->\n  <p>None</p>\n}\n"));
    assert!(fmt_res.formatted.contains("<pre>  keep   exact\n   spacing  </pre>"));
    assert!(fmt_res.formatted.contains("  <div\n    class=\"card\"\n"));
    let second_pass = format_angular_template(&fmt_res.formatted, &FormatOptions::default());
    assert!(!second_pass.changed, "Formatter must be idempotent:\n{}", fmt_res.formatted);

    // Inline `@Component({ template: `...` })` in `.ts`
    let inline_ts = "import { Component } from '@angular/core';\n@Component({\n  selector: 'app-inline',\n  template: `@if(ok){<span>Yes</span>}@else{<span>No</span>}`\n})\nexport class InlineComp {}\n";
    let inline_res = format_angular_file("src/inline.component.ts", inline_ts, &FormatOptions::default());
    assert!(inline_res.changed);
    assert!(inline_res.formatted.contains("template: `\n    @if (ok) {\n      <span>Yes</span>\n    } @else {\n      <span>No</span>\n    }\n  `"));

    // 2. Verify `ngrs migrate unit-test` (Karma/Jasmine -> Vitest & Bun)
    set_global_file_system(Arc::new(OsFileSystem::new()));
    let ws = create_temp_workspace("migrate_unit_test");

    fs::write(
        ws.join("angular.json"),
        r#"{
  "version": 1,
  "projects": {
    "demo": {
      "architect": {
        "test": {
          "builder": "@angular-devkit/build-angular:karma"
        }
      }
    }
  }
}
"#,
    )
    .unwrap();

    fs::write(
        ws.join("src/app/orders.service.spec.ts"),
        r"interface OrderService {
  fetchAll(): string[];
  save(item: any): Promise<boolean>;
  readonly token: string;
}

fdescribe('OrderService', () => {
  let mockSvc: jasmine.SpyObj<OrderService>;
  let cb: jasmine.Spy;

  beforeEach(() => {
    jasmine.clock().install();
    mockSvc = jasmine.createSpyObj<OrderService>('OrderService', ['fetchAll', 'save'], { token: 'abc' });
    cb = jasmine.createSpy('onDone');
  });

  afterEach(() => {
    jasmine.clock().uninstall();
  });

  fit('migrates spies, matchers, calls, and clock', () => {
    const local = { ping: () => 0, run: (x: any) => x, seq: () => 'x', boom: () => {} };
    spyOn(local, 'ping').and.returnValue(99);
    spyOn(local, 'run').and.callThrough();
    spyOn(local, 'seq').and.returnValues('first', 'second');
    spyOn(local, 'boom').and.throwError('bad-state');
    spyOnProperty(mockSvc, 'token');
    mockSvc.save.and.resolveTo(true);

    jasmine.clock().tick(250);
    cb('hello');
    expect(cb.calls.count()).toBe(1);
    expect(cb.calls.mostRecent().args).toEqual([jasmine.any(String)]);
    expect(local.ping() === 99).toBeTrue();
    expect(false).toBeFalse();
    expect(['a', 'b']).toHaveSize(2);
    expect({ id: 1, tag: 'ok' }).toEqual(jasmine.objectContaining({ id: 1 }));
    cb.calls.reset();
  });

  xit('handles async done callback', (done: DoneFn) => {
    setTimeout(() => {
      if (false) {
        done.fail('err');
      }
      done();
    }, 5);
  });
});
",
    )
    .unwrap();

    let rep = migrate_project(&MigrateOptions {
        workspace_root: ws.clone(),
        project_tsconfig: None,
        schematic: "unit-test".to_owned(),
        dry_run: false,
        force: false,
        format: "json".to_owned(),
    });
    assert!(rep.total_edits >= 18, "Expected >=18 edits, got {}", rep.total_edits);

    let migrated_ng = fs::read_to_string(ws.join("angular.json")).unwrap();
    assert!(migrated_ng.contains("\"@ngrs/build:unit-test\""));

    let migrated_spec = fs::read_to_string(ws.join("src/app/orders.service.spec.ts")).unwrap();
    assert!(migrated_spec.contains("import { vi } from 'vitest';"), "missing vitest import:\n{migrated_spec}");
    assert!(migrated_spec.contains("describe.only('OrderService'"), "missing describe.only:\n{migrated_spec}");
    assert!(migrated_spec.contains("(OrderService & Record<string, any>)"), "missing SpyObj type:\n{migrated_spec}");
    assert!(migrated_spec.contains("ReturnType<typeof vi.fn>"), "missing Spy type:\n{migrated_spec}");
    assert!(migrated_spec.contains("vi.useFakeTimers()"));
    assert!(migrated_spec.contains("vi.useRealTimers()"));
    assert!(migrated_spec.contains("vi.advanceTimersByTime(250)"));
    assert!(migrated_spec.contains("({ fetchAll: vi.fn(), save: vi.fn(), token: 'abc' } as unknown as (OrderService & Record<string, any>))"));
    assert!(migrated_spec.contains("cb = vi.fn();"));
    assert!(migrated_spec.contains("vi.spyOn(local, 'ping').mockReturnValue(99)"));
    assert!(migrated_spec.contains("vi.spyOn(local, 'run');"));
    assert!(migrated_spec.contains("vi.spyOn(local, 'seq').mockReturnValueOnce('first').mockReturnValueOnce('second')"));
    assert!(migrated_spec.contains("vi.spyOn(local, 'boom').mockImplementation(() => { throw new Error('bad-state'); })"));
    assert!(migrated_spec.contains("vi.spyOn(mockSvc, 'token', 'get')"));
    assert!(migrated_spec.contains("mockSvc.save.mockResolvedValue(true)"));
    assert!(migrated_spec.contains("cb.mock.calls.length"));
    assert!(migrated_spec.contains("cb.mock.lastCall"));
    assert!(migrated_spec.contains("expect.any(String)"));
    assert!(migrated_spec.contains(".toBe(true)"));
    assert!(migrated_spec.contains(".toBe(false)"));
    assert!(migrated_spec.contains(".toHaveLength(2)"));
    assert!(migrated_spec.contains("expect.objectContaining({ id: 1 })"));
    assert!(migrated_spec.contains("cb.mockClear()"));
    assert!(migrated_spec.contains("it.skip('handles async done callback', () => new Promise<void>((done, __ngrsReject) => {"));
    assert!(migrated_spec.contains("__ngrsReject('err')"));

    let _ = fs::remove_dir_all(&ws);
}
