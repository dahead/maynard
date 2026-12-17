# Todos maynard

Offene Vorhaben. Die Nummern bleiben fest: Erledigtes wird entfernt, die übrigen Punkte behalten ihre Nummer.

## 1. Weitere Controls aus filemar

Wie der Text-Input (`gpui_text_input`) sollen allgemeine Controls aus filemar, ohne dessen Fachlichkeit, als
eigene Crates nach maynard (hier committen, filemar übernimmt sie mit `make sync-maynard`). Reihenfolge:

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
