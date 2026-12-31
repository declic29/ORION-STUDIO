# Space Verb

Une réverbe à neuf espaces, tirée de [Sp9ceVerb](https://github.com/MistaMin/Sp9ceVerb) de Marcos Quirino Deida (OpenGrid),
révision `22c8044811a27f9c61ed89872bfbf4ca2554c4d5`, sous licence MIT (`LICENSE`).

- `src/engine.rs`, `src/params.rs`, `src/preset.rs` : le moteur, tel que son auteur l'a écrit.
- `src/view/` : ses trois vues (surface, océan, orbite), dessinées dans une image. Seule l'analyse du son est à part.
- `presets/` : ses 38 presets.
- `src/lib.rs` : la durée de la queue de réverbe et la liste des presets.

Le reste (le plug-in et sa fenêtre) est dans `crates/dsp/src/plugins/space_verb.rs` et
`crates/ui-egui/src/panels/space_verb.rs`.
