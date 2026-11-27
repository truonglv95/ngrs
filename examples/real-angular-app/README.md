# Real Angular 21 Showcase (`@ngrs/build`)

A full-featured Angular 21 CLI application (`zoneless` signals, lazy `@angular/router` routes, `FormsModule` + `model()`, `@defer`, custom pipes/directives, component + global SCSS, and `fileReplacements`) integrated with `@ngrs/build` (`@ngrs/vite` + `@ngrs/compiler` + Vite 8 Rolldown).

## Commands

```bash
# Start live HMR development server via Angular CLI Architect (@ngrs/build:dev-server)
npm run dev
# or: npm start

# Build optimized production bundle via Angular CLI Architect (@ngrs/build:application)
npm run build

# Start live HMR development server directly via native ngrs CLI
npm run dev:ngrs

# Build optimized production bundle directly via native ngrs CLI
npm run build:ngrs
```
