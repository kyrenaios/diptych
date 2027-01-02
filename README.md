# Diptych

The Greek and Latin classics on your desktop, each facing its translation.

![The Iliad in Diptych, with the dictionary open at μῆνιν](screenshot.png)

- Original and translation side by side, or one below the other in a narrow
  window, with notes
- Double-click any Greek or Latin word for its entry in Liddell-Scott-Jones or
  Lewis and Short: inflected forms are recognised
- Ask an AI about the passage: answers cite its lines, and each citation is
  checked against the text
- Underline words or lines and add notes, your own or proposed by the AI
- Save a question with its answer, to open again without the AI
- Favorite authors and works
- Solarized (also dark or light as the system is), Sepia, Nord and Gruvbox
  palettes, or the system's colours, and your choice of typefaces, among them
  those of the Greek Font Society
- Native GTK 4, and works offline apart from the AI

The translations and notes are by the
[Humanitext Reader](https://reader.humanitext.ai/), and made by AI: they can be
wrong. Diptych is unofficial, and not connected to Humanitext, Perseus or
Logeion.

## Install

You need Rust, GTK 4.14, libadwaita 1.7 and `glib-compile-resources`. Then:

```
make install PREFIX=$HOME/.local
```

or `make && sudo make install` for everyone. On Arch Linux there is a
[PKGBUILD](packaging/arch/PKGBUILD).

Recommended typefaces are GFS Didot, EB Garamond and Fira Sans.

## Get the texts

Diptych comes without texts, and offers to download them when it first opens:
one file of about 155 MB, from
[its releases](https://github.com/kyrenaios/diptych-texts/releases). You can
pause the download, and it goes on where it was. Or download the file yourself,
on any computer, and choose Open a file.

Settings has a button to look for newer texts: Diptych never does so by itself.
If you have the pages that earlier versions fetched one by one, they go on
working. You can change to the file there too, and then delete them: your notes
are kept apart, and stay.

The dictionaries (55 MB to download, about 480 MB on the disk) are offered the
first time you look up a word.

## Ask an AI

Answers come through a command-line program that you have set up and logged in
to: `agy` for Gemini and others, or `claude` for Claude. The passage and your
question are sent to that service.

Each answer can be saved. The question then comes first among the suggestions
of that passage, and opens with its answer at once.

## Take notes

Select words in the text, or click a line number and Shift-click another, then
choose Underline or Add note. A click on an underline shows its note, and all
of them are in the Notes tab.

You can also ask for notes, such as "annotate the difficult forms". The AI
proposes them, each is looked for in the passage, and you choose which to add.

Your notes and saved questions are in `~/.local/share/diptych/notes.sqlite`.
That is the file to back up: everything else can be downloaded again.

## Keys

| Key | |
|---|---|
| Ctrl+K | Go to a work |
| Ctrl+L | Ask about the passage |
| Ctrl+U, Ctrl+M | Underline what is selected, or add a note |
| Ctrl+Enter | Save the note |
| Alt+Left, Alt+Right | Previous and next page |
| Ctrl+Plus, Ctrl+Minus | Larger and smaller text |
| F9, F10 | Show or hide the panes |
| Ctrl+Comma | Settings |
| F1 | About, with the credits |

## Android

<p>
  <img src="android/screenshots/iliad.png" width="24%" alt="The Iliad line by line with its translation, and the meaning of ἄειδε">
  <img src="android/screenshots/dictionary.png" width="24%" alt="The Apology in Greek only, with the dictionary open at κατηγόρων">
  <img src="android/screenshots/library.png" width="24%" alt="The library, with a picture for every author">
  <img src="android/screenshots/ovid.png" width="24%" alt="The page of Ovid's Metamorphoses">
</p>

`android/` holds an app for Android 9 and later, over the same core, with the
look of Greek vases:

- The original with its translation line by line, or the original alone: swipe
  sideways to turn the page over to the translation
- Tap a word for the dictionary, or hold it to see its meaning and select more
- A picture for each of the 201 authors, black on clay for the Greeks and clay
  on black for the Romans
- Comes with Homer, and downloads the other texts in the background, or takes
  them from a file
- Questions to Gemini or Claude with your own API key
- Typefaces of the Greek Font Society, or your own font files

To build it you need the Android SDK and NDK, a JDK, and the Rust targets
`aarch64-linux-android` and `x86_64-linux-android`. With `ANDROID_HOME` and
`ANDROID_NDK_ROOT` set:

```
android/native.sh
cd android && gradle assembleDebug
```

`gradle testDebugUnitTest` runs its tests without a phone. After changing
dependencies, run `licenses/collect.py`.

## Licence and credits

Diptych's own code is under the [MIT licence](LICENSE). What it downloads is
not part of it, and has its own licences:

- Translations and notes: Humanitext Reader, AI translation, CC BY 4.0
- Greek and Latin texts: the Perseus Digital Library, the Humanitext Project,
  Open Greek and Latin, Digital Digesta, and the Institut für neutestamentliche Textforschung,
  CC BY-SA or CC BY; the Source tab says which for each work
- The file of the texts as a whole: CC BY-SA 4.0. It holds the text of the pages
  of the Humanitext Reader, otherwise unchanged
- Dictionaries: the Perseus Digital Library, corrected by Helma Dik and
  Logeion, CC BY-SA 4.0
- Forms of words: Morpheus, by the Perseus Digital Library, CC BY-SA 3.0 US,
  prepared by P. J. Heslin for Diogenes

The Rust libraries are listed in
[licenses/third-party.txt](licenses/third-party.txt), the sample page of the
tests in [its own credits](tests/fixtures/README.md). The passages in the
screenshot are from the Humanitext Reader and the Perseus Digital Library, and
the dictionary entry from Perseus and Logeion.

## For maintainers

- `core` is what does without a screen, `desktop` the GTK app, and `maintain`
  the tools that make the file of the texts.
- `cargo run --release -p diptych-maintain --bin diptych-sync` fetches the pages
  of the Humanitext Reader that are new or changed, at most two a second. Only
  the maintainer needs to: please do not run it to get the texts.
- `diptych-release texts PAGES FOLDER` makes the file from them, and the
  `texts.json` that the apps look at. `diptych-release dictionaries` does the
  same with the dictionaries, for the phone. All go into a release named by its
  date.
