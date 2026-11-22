# Working on Ferment DJ

- This is an independent Rudiment package, not part of the Hypr Cargo workspace.
  Use only public SDK APIs; do not import app/private workspace state or add
  DJ-specific handlers to Hypr. Local SDK path dependencies are temporary
  development dependencies, not a published distribution format.
- Read the active technical plan in
  `../ferment-hypr/docs/dev/rudiments-dj.md` before task changes. Track completed
  work, remaining scope and actual checks in `../ferment-hypr/TODO.md`.
- Interim technical notes belong in `../ferment-hypr/docs/dev/`. Do not publish
  prototype behavior as a stable SDK or a functioning installed DJ instrument.
- Keep package/control, audio processing and UI boundaries explicit. The current
  control process protocol does not carry audio buffers and is not an OS sandbox.
- `skills/<name>/SKILL.md` and its references are embedded into the native
  manifest at packaging time by the shared `ferment-skill-files` loader. A skill
  explains existing project SDK commands; it adds no tool or permission. Keep
  its IDs and argument shapes aligned with the registered schemas and its
  helpers within the `project_script` budget (32 SDK calls, about 10 s).
- Tests must distinguish offline PCM processing, actual installed-process
  integration, realtime device playback and native UI. Passing one does not
  establish the others. No user files, audio devices or production installations
  should be touched by default tests.
- Preserve project Space/Shift+Space behavior. Independent Deck transports do
  not follow project pause/seek/loop by default. Closing an editor never owns
  the lifetime of playback.
- Check available disk before builds. Use bounded builds, no incremental cache
  and no full desktop/release build for a pure package probe. Keep generated
  build/package artifacts out of source control; do not clean unrelated caches.
