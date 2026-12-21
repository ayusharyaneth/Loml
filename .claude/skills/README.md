# Deryxen design skill registry

These skills were inspected, de-duplicated and installed from the supplied URL list.
Each folder holds the upstream `SKILL.md` unchanged (Claude Code compatible project
skill layout). Nothing was renamed or rewritten.

## Installed skills

| Skill | Source | Main capabilities | Used in Deryxen for |
| --- | --- | --- | --- |
| ui-ux-pro-max | nextlevelbuilder/ui-ux-pro-max-skill `.claude/skills/ui-ux-pro-max` (#1, #3) | Design intelligence, UX rules, colour/type/layout choices | Palette, type scale, control sizing, UX rules in `theme.rs` |
| ui-styling | nextlevelbuilder/ui-ux-pro-max-skill `cli/assets/skills/ui-styling` (#2) | Design tokens, component states, dark mode | Token naming, state coverage (reference only; its web stack was not installed) |
| penpot-uiux-design | github/awesome-copilot `skills/penpot-uiux-design` (#4) | UI/UX review checklist | Control states, contrast, spacing review |
| hallmark | nexu-io/open-design `plugins/community/hallmark` (#5) | Anti-slop visual direction | Removing AI tells (eyebrows, dot meta, card kit) |
| taste-skill | nexu-io/open-design `skills/taste-skill` (#6, #13, #45; duplicate of Leonxlnx/taste-skill) | Visual taste, composition | Fluent direction, restraint, hierarchy |
| wireframe | paperclipai/paperclip bundled `product/wireframe` (#7) | Layout structure before styling | Screen structure: settings columns, dock settings, drive cleaner |
| critique | nexu-io/open-design `design-templates/critique` (#8) | Design critique | Self-review of each screen |
| emil-design-eng | nexu-io/open-design `skills/emil-design-eng` (#9) | Interaction and engineering craft | Control feedback, timing |
| ux-theming | microsoft/vscode `.github/skills/ux-theming` (#10) | Theme token architecture | Light/dark `Palette` tokens and `apply_style` |
| power-bi-report-design-consultation | github/awesome-copilot `skills/power-bi-report-design-consultation` (#11) | Data presentation guidance | Gauges, stat rows, history tables |
| frontend-design | anthropics/skills `skills/frontend-design` (#12, #20) | Distinctive, non-template visual design | Removing default AI patterns; writing and hierarchy rules |
| emilkowalski skills: animate, animation-vocabulary, apple-design, improve-animations, break-ui | emilkowalski/skills (#14, #17, #21, #28, #31, #32, #46; also mirrored on aiforui.dev #28-#32 and agenticskills.io) | Motion vocabulary, easing, duration, interaction review | Fade, hover, toggle and dock motion; reduced-motion checks |
| impeccable | pbakaus/impeccable `.claude/skills/impeccable` (#15, #26) | Slop detection, critique, audit | Final UI audit |
| unslop | heydamir/unslop `skills/unslop` (#16) | Deterministic AI-style detection | Removing AI-style labels and meta |
| improve-ui | ibelick/skills `skills/improve-ui` (#18, #19) | Evidence-based UI improvement | Fixing only proven presentation defects |
| better-ui | jakubkrehel/skills `skills/better-ui` (#22, #43) | Radius, icon, surface polish | Nested radius rule, icon stroke, quiet surfaces |
| interface-design | Dammyjay93/interface-design `.claude/skills/interface-design` (#23, #27) | Craft-first product interface design | Intent, hierarchy, token design |
| frontend-ui-engineering | addyosmani/agent-skills `skills/frontend-ui-engineering` (#24) | Frontend engineering quality | State handling, layout robustness |
| ui-ux-taste-skill | HarshithNayakaL/ui-ux-taste-skill `ui-ux-taste` (#25) | UI/UX taste checklist | Final consistency pass |
| ui-research, prototype | emilkowalski/skills (#29, #30; also on aiforui.dev) | Research and prototype method | Screen structure reasoning |
| dembrandt | dembrandt/dembrandt-skills `skills/dembrandt` (#33) | Design-system craft (elevation, motion, states) | Elevation and state polish |
| shadcn | shadcn/ui `skills/shadcn` (#36) | Component conventions | Reference only (not installed as a web stack) |
| material-3 | hamen/material-3-skill `skills/material-3` (#37) | Material 3 tokens and states | Reference for state/elevation only |
| unslopovich | erkamyaman/unslop-anything (renamed from unslopovich) (#38) | AI-slop removal | Copy and label cleanup |
| make-interfaces-feel-better | jakubkrehel/make-interfaces-feel-better (#39) | Micro-interaction polish | Hover, press, focus feedback |
| better-interface | jakubkrehel/skills `skills/better-interface` (#41) | Interface clarity | Hierarchy and grouping |
| better-layout | jakubkrehel/skills `skills/better-layout` (#42) | Grouping, alignment, resize behaviour | Spacing groups, card vs divider choices |
| apple-ui-designer | heyman333/atelier-ui `skills/apple-ui-designer` (#44) | Premium desktop craft | Typography and restraint |
| minimalist-ui (§) | listed on aiuxplayground.com (#47) | Minimalism | See note below |

## Not installed

- **minimalist-ui (#47)** and **redesign-existing-projects (#40, listed under "break-ui" as well)**:
  the catalog page points to `Leonxlnx/taste-skill` branches `skills/minimalist-skill` and
  `skills/redesign-skill`. Both paths return 404 on the current upstream tree; the catalog
  page holds only a promotional description, no usable instructions. `break-ui` (a
  different skill, from emilkowalski/skills) was installed from #40.
- **Duplicates were skipped on purpose**: #13, #45 (taste-skill), #20 (frontend-design),
  #27 (interface-design), #28-#32 (Emil Kowalski skills), #43 (better-ui), #46 (apple-design),
  #34/#35 (uichemy pages mirror taste-skill / ui-ux-pro-max), #18 (ui-skills root hub).
- **Web-only stacks were not installed**: Tailwind/shadcn/Radix are not added to the Rust
  project. Deryxen keeps its `eframe`/`egui` architecture.
