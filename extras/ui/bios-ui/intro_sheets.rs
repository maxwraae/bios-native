//! Build's and Verify's "how it works" sheets, cut from crates/bios-ui/src/intro.rs (they use
//! its `Sheet`, `Section` and `Span` types; `use Span::{Bold as B, Code as C, Mark as M, Text as T};`).

pub const BUILD: Sheet = Sheet {
    title: "Build",
    lede: "Put things into this construct, one plasmid each, and get the pieces to order.",
    columns: [
        &[Section {
            title: "Four questions, top to bottom",
            items: &[
                &[
                    B("Where to cut"),
                    T(
                        " \u{2014} the two pickers in the map's tool row. The ring redraws as you pick; click a cut site's name on the map to fill a picker. ",
                    ),
                    B("all"),
                    T(" lets in the enzymes that cut more than once."),
                ],
                &[
                    B("What goes in"),
                    T(
                        " \u{2014} paste inserts (from Excel, a FASTA, one sequence per line), drop files anywhere, upload, or take a construct or a whole folder from the project. A row each, one plasmid each. Names come with the things; nothing is typed.",
                    ),
                ],
                &[B("Settings"), T(" \u{2014} the longest piece your supplier makes and the overlap temperature, in the footer.")],
                &[
                    B("Compute"),
                    T(
                        ", then read the footer before you commit: how many designs, how many pieces, the longest, the temperatures, the warnings. Rows with a problem come to the top. Adjust, recompute, then ",
                    ),
                    B("Build"),
                    T("."),
                ],
            ],
        }],
        &[Section {
            title: "What you get",
            items: &[
                &[M(Swatch::DotBuild), T(" a blue folder in the rail: a copy of the backbone exactly as it was, and every plasmid built into it.")],
                &[T("Each design is a real construct. Open it, edit it, drop reads on it in Verify.")],
                &[T(
                    "Open a row for its pieces, with the overlaps to check. Build more into the same backbone and it joins the folder, so the designs stay comparable.",
                )],
            ],
        }],
    ],
};

pub const VERIFY: Sheet = Sheet {
    title: "Verify",
    lede: "Drop a sequencing run. Every map is a row, every file is a chip on the map it belongs to, and the foot of the page says the next thing to do.",
    columns: [
        &[
            Section {
                title: "Reading a result",
                items: &[
                    &[T(
                        "One line of numbers: how many reads are from this construct, how much of it they covered and how deep, and what differs \u{2014} each kind of change named as what it is.",
                    )],
                    &[
                        M(Swatch::Agree),
                        T(" grey agrees with the map \u{b7} "),
                        M(Swatch::Differ),
                        T(" red differs \u{b7} "),
                        M(Swatch::Thin),
                        T(" amber is too few reads to say \u{b7} "),
                        M(Swatch::None),
                        T(" nothing is no reads. The same four everywhere on the page."),
                    ],
                    &[
                        M(Swatch::DotPick),
                        T(" matches \u{b7} "),
                        M(Swatch::DotCaveat),
                        T(" gaps, or too few reads \u{b7} "),
                        M(Swatch::DotFail),
                        T(" differs \u{b7} "),
                        M(Swatch::DotQuiet),
                        T(" no reads, or not this construct."),
                    ],
                    &[T(
                        "A chip is one file, named by what tells it apart from the others on its map. Its colour is your call and its small dot is what Bios found. Open a row for every file by its whole name and its numbers.",
                    )],
                    &[T("Open a run and its own "), B("?"), T(" explains every colour and shape on the alignment.")],
                ],
            },
            Section {
                title: "Saying what you decided",
                items: &[
                    &[
                        T("The foot says "),
                        B("Call"),
                        T(" and how many are waiting. Press it, or a map's name, and you are on the first file nobody has called. "),
                        B("1"),
                        T(" good, "),
                        B("2"),
                        T(" not good, "),
                        B("3"),
                        T(
                            " cannot tell. Each one records your call and moves to the next file nobody has judged, and the last one brings you back here.",
                        ),
                    ],
                    &[T(
                        "Your call and what Bios found are kept separately, including when they disagree: a green chip with a red dot is you overruling Bios, and it stays visible.",
                    )],
                    &[
                        T("When every file has a call the foot offers "),
                        B("Copy"),
                        T(": one line per file you called good, its name and its map, for the freezer."),
                    ],
                    &[T(
                        "Nothing is ever pre-selected. When Bios is right you press the same key over and over, and the one time it is not, you notice.",
                    )],
                ],
            },
        ],
        &[Section {
            title: "What to drop",
            items: &[
                &[
                    C(".fastq"),
                    T(" or "),
                    C(".fastq.gz"),
                    T(
                        " files and map files together, as many as came back. Bios aligns paired reads on the server. They are kept in the verification alongside the map, so a result can always be traced back to the reads behind it.",
                    ),
                ],
                &[T("The two files of one sample (read 1 and read 2) are paired on their own, by name or by the reads themselves.")],
                &[T(
                    "Maps become rows the moment they land. Bios places each file on the map its name fits; anything it cannot place waits at the top of the page, where you drag it onto a row or press auto-place once the right map is there.",
                )],
                &[T("Nothing is aligned until you press Run. Each drop is kept against a copy of the map as it was that day.")],
            ],
        }],
    ],
};
