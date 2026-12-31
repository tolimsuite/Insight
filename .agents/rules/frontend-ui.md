# Frontend UI Rules

These rules apply to every frontend application and shared UI package in the repository.

> Insight has two initial frontend apps: `web/apps/visual` (monitor wall) and `web/apps/mgt`
> (admin console). Both use Umi Max and Ant Design and consume the shared BrainID-aligned
> design system in `web/packages/site-ui` (`@insight/site-ui`): its `tokens.css` and Ant Design
> theme configuration are the only design-token source, and both apps wrap the router in
> `SiteThemeProvider` and use `SiteLayout`. Apply these rules to these apps and to any future
> shared UI package.

## Design System

- Build on one component library and one design-token source. Do not mix component libraries or
  copy primitives from another library.
- Put components or tokens shared by both apps in a shared web package; app code consumes them
  instead of re-implementing primitives. Keep per-app visuals in the app that owns them.
- Extend a library component instead of hand-rolling the same primitive.
- Before adding a UI dependency, confirm the existing library does not already cover the need.
- Keep library and token versions aligned across apps in one place.

## Styling

- Style with the design tokens defined in the shared token source (CSS variables, theme file, or
  the chosen styling system). Do not hard-code colors, spacing, radii, or shadows the theme
  already defines.
- Use one styling approach across the frontend; do not mix competing styling systems.
- Express component variants through the established variant mechanism, not manual class-string
  conditionals.
- Do not override component internals through global selectors; pass the supported props or
  adjust the component source.

## Source Layout

- Follow the frontend workspace layout documented in the repository. Keep app-wide shared
  components and hooks in shared locations and feature code under feature directories.
- Only create a directory when it holds files; do not commit empty directories.
- Promote a shared asset or hook out of a feature only when at least two features use it.

## Feature Modules

- Organize each page feature in its own module directory with:
  - an entry file for layout wiring, early-return states, and composing feature hooks and
    components;
  - `components/` for feature UI, including stateful form and panel components;
  - `hooks/` for feature-private state, effects, and submit logic;
  - a model file for feature types, constants, and pure helpers.
- Keep everything a feature uses inside that feature. Do not import between sibling feature
  modules.
- Keep the feature entry export name stable so route entries keep resolving the module.

## Routes

- Keep route definitions in the router directory defined by the project; group them by concern
  with pathless folders where the router supports it.
- Keep route files thin: the route definition, search validation, and wiring to the feature
  entry. Do not put page markup or feature logic in route files.
- The root route owns the document shell and global chrome and must define not-found and error
  fallbacks.

## Motion

- Use one animation engine across the frontend. Do not add a second animation library.
- Use the shared `AmbientGlow`, `PageTransition`, `Reveal`, and `Cascade` primitives from
  `@insight/site-ui` instead of re-implementing transitions or importing animation libraries.
- Animate transform and opacity only; do not animate layout properties.
- Use tokens for durations and easing; do not scatter magic numbers across components.
- Every animation must respect the user's reduced-motion preference and land on the final state
  instantly when motion is reduced.
- Do not run competing animations on the same element; clean up animations on unmount.

## Charts

- Use one charting library and the shared theme. Do not hard-code chart colors; derive them from
  the token palette, including dark mode.
- Size chart containers with layout classes and give every non-decorative chart an accessible
  label.

## Notifications

- Use the shared notification API for transient messages. Do not build a custom toast, and do
  not use inline banners for transient errors.
- Surface data-loading errors as global notifications, not inline `Alert` banners. Use stable
  identifiers, severity-appropriate variants, an optional retry action, and clear the notice
  when the data reload succeeds. Informational empty/disabled states may stay inline.
- Use severity-appropriate variants and stable identifiers so repeated messages replace instead
  of stacking.

## Accessibility

- Every interactive component must be reachable and operable by keyboard, with visible focus
  states.
- Preserve ARIA attributes, focus management, and keyboard handlers provided by the component
  library.
- Do not remove semantic structure; use landmarks, headings, and labels as intended.
- Meet WCAG 2.1 AA contrast for text and interactive elements.

## Review

- Confirm no second component library, styling system, animation library, or charting library
  appears in any package manifest.
- Confirm new UI uses shared tokens, preserves keyboard and ARIA behavior, and honors reduced
  motion.
