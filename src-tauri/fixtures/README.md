# Built-in fixture profiles

Each `*.json` file is one `FixtureProfile` (same format as the user library in
`<data dir>/beamline/fixtures/`). They are embedded into the binary at compile
time via `src/model/library.rs` — add new files to `BUILTIN_SOURCES` there.
The file name must equal the profile `id`.

Users can customize a built-in profile in the app; the customized copy is stored
in their library and can be reset to the version shipped here.

| Profil | Quelle |
|---|---|
| `eurolite-led-tmh-6` | Steinigke Showtechnic Manual Doc 00057930 v2.0 (Art. 51785962) |
| `purelight-muvy-spot-one` | Music Store Manual Rev. 05/2022 (10ch/12ch) & Rev. 12/2019 (9ch/11ch) |
| `laserworld-el-230rgb-mk2` | Laserworld Manual (9ch) + OFL-Farbmapping des baugleichen EL-400RGB MK2 |
| `eurolite-led-bc-6` | Steinigke Showtechnic Manual Doc 00077416 v1.5 (Art. 51918806) |
| `lightmaxx-led-nano-par-12x1w` | Music Store Manual & Open Fixture Library (LIG0013274-000) |
| `vymaksras-led-par-oem` | Kein Datenblatt; gängige China-OEM-Modi (7ch/8ch/3ch/4ch) |
