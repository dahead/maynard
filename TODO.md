# Todos maynard

Offene Vorhaben. Die Nummern bleiben fest: Erledigtes wird entfernt, die übrigen Punkte behalten ihre Nummer.

## 1. Weitere Controls aus filemar

Wie der Text-Input (`gpui_text_input`) sollen allgemeine Controls aus filemar, ohne dessen Fachlichkeit, als
eigene Crates nach maynard (hier committen, filemar übernimmt sie mit `make sync-maynard`). Reihenfolge:

1. **Popup-Menü** samt Tastatur-Cursor und Platzierung: in maynard fertig (`gpui_popup` mit `Placement`, `Layer`,
   `PopupArea`, `EDGE_MARGIN` und dem Element `popup`; `gpui_popup_menu` mit `PopupMenu`, `MenuItem`, `Submenu`,
   `Move`/`Rows` und `MenuHost`; `gpui_text_input` öffnet sein Kontextmenü selbst, `FieldHost::open_menu` ist weg).
   Offen ist nur noch die Übernahme in filemar:
   - `MAYNARD_CRATES` im Makefile um `crates/gpui_popup` und `crates/gpui_popup_menu` ergänzen, dann
     `make sync-maynard`.
   - `widgets/menu` und `widgets/cursor.rs` durch die Crate ersetzen: `MenuEntry::item(…)` wird
     `MenuItem::new(…).into()`, `MenuEntry::submenu`/`keyed_submenu` wird `Submenu::new`/`Submenu::keyed`,
     `MenuEntry::note` wird `MenuItem::note`; `Glyph`/`ModeIcon` als `MenuIcon`, `KeyboardShortcut` als `Keystroke`,
     `Step` als `Direction`, `Header { color }` als `Chip`, `Move::of_forwarded` als `ForwardedKey::cursor_move`.
   - Ein `MenuHost` für filemar: Palette als `MenuColors`, Metriken, `KeyboardShortcut::label` als Wortlaut,
     `widgets::Tooltip` als Tooltip; Key-Kontext des Menüs ist weiter „Menu“.
   - Popups über `PopupMenu::placed` bzw. `popup`: Dropdown und Menüleiste `Beside` unten, Kontextmenüs `At`;
     die nackten Prioritäten (1, 2, 10, 11) werden `Layer` (`Layer::WINDOW.popup()`, `.dialog()`,
     `Layer::deferred` für Hintergrund und Dialog); Textfelder in Dialogen bekommen `on_layer(dialog_layer)`.
2. **Scroll-Bereich mit Overlay-Scrollbar:** ebenso; der `FieldHost` behält danach nur Farben und Texte.
   Dazu die Empfängerseite fürs Hineinscrollen:
   - Bisher legt das fokussierte Control ein `Reveal` in einer thread-lokalen Variable ab, und nur der Scroll-Bereich,
     dessen Grenzen die Maske auf 1 px treffen, scrollt, nur senkrecht. Einfache Scroll-Listen (Öffnen mit,
     Tab-Sitzungen, Eigenschaften) und der Slider machen nicht mit.
   - Neu läuft ein Ziel (`bounds` und `clip` als Wertobjekt) den Weg der Tastenverarbeitung vom fokussierten Element
     nach außen: jeder Scroll-Bereich darauf scrollt so wenig wie nötig, auf seinen Achsen, und gibt das Ziel
     beschnitten auf seinen sichtbaren Teil weiter. Verschachtelte Bereiche scrollen so alle, von innen nach außen.
     Liegt der Clip des Ziels nicht im Bereich (Popup in einer verzögerten Ebene), bleibt der Bereich stehen.
   - Der Bereich gibt seine Achsen ausdrücklich an (eigener Typ), statt sie aus dem Kind-Element zu erraten. Die
     Rechnung bleibt `scrolled_into_view` mit Rand.
3. **Fokus und Tab-Stopps** (`Control`, Fokusring erst nach Tastatur, Tab bleibt im Dialog, Hineinscrollen).
   - Hineinscrollen, Senderseite: ausgelöst von einer Navigationstaste (Tab, Pfeile, Pos1/Ende, Bild auf/ab, ohne
     Modifier; ein Enum, einmal aus dem Tastendruck gelesen), wenn sich der Fokus dabei geändert hat, statt von
     „neu fokussiert und letzte Eingabe Tastatur“ beim Vorbereiten des Zeichnens (das trifft auch Fokuswechsel aus dem
     Programm). Das Control trägt in das Ziel seine Grenzen und seinen Clip ein.
   - Fokusfalle: bisher geht `cycle` bis zu 512 Schritte, bis irgendwo im Kontext-Stack „Dialog“ steht (Teilstring;
     zwei Dialoge übereinander unterscheidet das nicht, darum hat der Farbdialog eine eigene Kopie der Schleife). Neu
     ein Typ für die Falle mit ihrem `FocusHandle`: aktiv ist die innerste Falle, die den Fokus enthält; Tab geht
     `focus_next`/`focus_prev` weiter, bis der Fokus wieder in ihr ist, und hört auf, sobald sich ein Tab-Stopp
     wiederholt; ist keiner erreichbar, bekommt die Falle selbst den Fokus. Tab wirkt auch, wenn nichts fokussiert
     ist. Die Richtung ist ein eigenes kleines Enum in maynard (`Step` liegt in `filemar-core`). Keine globale
     Tabelle, in die sich jede Falle in jedem Frame einträgt: der Dialog-Host kennt die offenen Ebenen.
   - Offen, zu entscheiden: wohin der Fokus beim Schließen zurückgeht. Bisher verstreut: Dropdown und Farbwahl geben
     ihn ans vorige Element zurück, Dialoge und Kontextmenüs an die Liste. Wird das ein eigener Typ (vorheriges
     Element oder Liste)?
4. Offen, erst nach 1–3: Buttons, Checkbox, Toggle, Radio, Slider, Zahlenfeld, auswählbarer Nur-Lese-Text. Bringt
   wenig, solange maynard keine Widget-Bibliothek für andere Programme sein soll; Slider und Zahlenfeld bräuchten
   statt `Bounded` einen allgemeinen Trait, das Dropdown bliebe ein filemar-Adapter über dem Menü.

Lösungen ansehen, eigene bauen: gpui-kit von Longbridge (github.com/longbridge/gpui-kit, Apache-2.0) zeigt, wie es gehen
kann, mit `reveal_tab_focus` (Fokus per Tab ins Bild, Scroll-Bereiche von innen nach außen), `focus_trap` und
`positioner`/`popup` (Platzierung am Anker, Umklappen am Fensterrand); daraus stammen die Ideen in den Schritten 1–3.
maynard hat alle GPUI-Funktionen, die dafür gebraucht werden (`last_input_was_keyboard`, `intercept_keystrokes`,
`focus_next`/`focus_prev`, `contains_focused`, `content_mask`, `anchored`). Aus gpui-kit wird kein Code kopiert; maynard
bekommt eine eigene, schlanke Umsetzung (lehnt sie sich an einer Stelle eng an, nennt ein Kommentar die Herkunft). Weder
als Abhängigkeit noch als Kopie passt gpui-kit: es braucht seine eigene GPUI von crates.io, sein `Root` als
Fensterwurzel und sein Theme.

Bleibt in filemar: die Dateiliste und ihre Ansichten (GPUI hat für die Mechanik schon `uniform_list`/`list`), Glyphen,
Key-Kontexte, `FieldHost`, Umbenennfeld, Farbwahl, Modal- und Dialoggröße.
