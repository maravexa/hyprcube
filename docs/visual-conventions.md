# Hypr app visual conventions

HyprCube owns the [Vexa palette](decisions/0004-shared-palette.md). Use
semantic roles for canvas, text, selection, and urgency. Keep a visible focus
outline distinct from a selected fill. Pair color with a label, outline, or
shape when a state needs to be identifiable. Use a darker text color on
bright action fills. Check normal text against a 4.5:1 contrast target.

Keep title, body, secondary, and numeric roles consistent while allowing
each app to set its own sizes. HyprDeck has compact bars and larger drawers.
HyprCube has settings rows with room for labels and values. HyprSaver leaves
most of the window available for the shader. Test fallback fonts and long
labels at 1×, 1.25×, and 2× before adopting a shared font family.

Use Preview for a temporary view, Save for writing settings, and Revert for
restoring the saved state. Explain live Apply actions near the control.
Use the product names HyprSaver, HyprDeck, and HyprCube in prose and
lowercase for command names and configuration IDs.

Use a 24-unit grid as the starting point for shared control icons. Use
rounded strokes and check optical weight at the sizes each renderer draws.
Keep product marks distinct and recognizable at 16, 22, and 32 pixels.
Distribution logos and icons chosen by the user retain their own identity.

## Visual acceptance

- HyprSaver: Tab and Shift+Tab into the preview controls, type without
  firing a global shortcut, and close with the expected Escape behavior.
  Change palettes, reload a shader, and check thumbnails while the preview
  keeps animating. Record frame timing separately from screenshot comparison.
- HyprDeck: Check panel and drawer contrast with standalone Vexa, a shared
  palette, and a user theme. Open and close a drawer by keyboard and verify
  focus returns to the prior application.
- HyprCube: Use F6 to reach Appearance, edit a color using the keyboard, and
  verify focus and Custom after a save and reload. Repeated runs use isolated
  settings and an isolated compositor.
- Check composited text and focus against both dark and light backgrounds.
  Capture a representative screenshot from each candidate for the READMEs.

[W3C contrast guidance](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html)
and [visible focus guidance](https://www.w3.org/WAI/WCAG22/Understanding/focus-visible.html)
provide reference criteria for the visual checks.
