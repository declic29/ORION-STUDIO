# Les effets invités

Des effets d'autres auteurs, joués par leur propre code dans Orion-Studio. Tout est lié dans l'application, qui se distribue
donc, construite avec eux, sous AGPL-3.0 (`LICENSE`).

| Dossier | Origine | Licence | Ce qui est repris |
|---|---|---|---|
| `cpp/tube-channel` | [TubeChannel](https://github.com/MistaMin/TubeChannel) `a35b63e9f58e707ed9f048e0806229d7d5a860dd` | MIT | le moteur Eco, celui avec lequel il s'ouvre. Les moteurs Circuit et HQ demandent des fichiers que l'auteur ne publie pas |
| `cpp/this-is-the-voice` | [ThisIsTheVoice](https://github.com/pehadavid/ThisIsTheVoice) `7ea2a8022149816528eafac2d1b2e720932ac180` | MIT | tout le moteur |
| `cpp/open-mastering` | [Open Mastering Studio](https://github.com/aloomens/open-mastering-studio) `10e0e997f4aabd33b1477e2f8ca617819e51072f` | AGPL-3.0 | toute la chaîne et ses mesures |
| `cpp/skunk` | [SKUNK](https://github.com/mackie1985/SKUNK) `4604ec351e10b55864f9d6cc22bf1e4a3feb4bb8` | AGPL-3.0 | les amplis, pédales, baffles, micros et pièces ; sans les captures NAM ni les réponses chargées |
| `src/ross_vu.rs` | [ROSS VU](https://github.com/RickRossati/ross-vu) `12767691867c667f9177cd3d4d303f2ffeed6d09` | GPL-3.0 ou ultérieure | la mesure du VU-mètre de la tranche master, réécrite en Rust |

`cpp/shim/juce_dsp` est écrit pour ce projet : les quelques classes de JUCE dont la chaîne de mastering se sert. `cpp/*.cpp`
relie chaque effet à l'interface commune de `cpp/guests.h`. Les paramètres et les presets sont dans
`crates/dsp/src/plugins/guests/`, les fenêtres dans `crates/ui-egui/src/panels/guests/`.
