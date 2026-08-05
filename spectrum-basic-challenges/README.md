# Sinclair BASIC challenges (for kids, ~8 years)

Printable worksheets that teach Sinclair BASIC on the ZX Spectrum, one command
at a time. The child-facing text is **German** (matching the programs in
[`programs/`](../programs)); this README is for the grown-up doing the printing.

## The sheets

| Sheet | Command | Builds on |
|---|---|---|
| [`01-print.md`](01-print.md) | `PRINT` — text and numbers | — |
| [`02-input.md`](02-input.md) | `INPUT` — words and numbers | PRINT |
| [`03-let.md`](03-let.md) | `LET` — variables | PRINT, INPUT |
| [`04-if-then.md`](04-if-then.md) | `IF … THEN` — decisions (and `GO TO`) | everything above |

Each sheet has the same shape:

1. **Erklärung** — what the command does, in kid words.
2. **Beispiele** — short programs *with* their output, to read and understand.
3. **Rätsel** — programs *without* output: the child guesses what the Spectrum
   will print and writes it on the answer lines.
4. **Abtipp-Programm** — a longer, fun listing to type in and run, with
   "what if you change this?" experiments at the end.

Answers to all Rätsel are in [`loesungen.md`](loesungen.md) — a separate file
on purpose, so the worksheets stay peek-proof. Print it only for yourself.

## Converting to PDF

With [Nix](https://nixos.org) installed, everything needed (pandoc + XeLaTeX)
comes from the dev shell — nothing to install by hand:

```sh
nix develop
./make-pdf.sh                   # worksheets 01..04 -> spectrum-basic-challenges.pdf
./make-pdf.sh --with-solutions  # same, with the answer sheet appended at the end
```

The script combines all worksheets into **one PDF**, each sheet starting on a
fresh page. The solutions are left out by default so the printout stays
peek-proof.

Without Nix, any Markdown-to-PDF route works — pandoc installed some other
way (`./make-pdf.sh` just needs `pandoc` and `xelatex` on the PATH), VS Code's
*Markdown PDF* extension, Typora, or printing the GitHub rendering from the
browser. The sheets use only plain headings, text and code blocks, so nothing
fancy is required.

## Notes on authenticity

- Listings follow **Sinclair BASIC** rules: `LET` is mandatory, `GO TO` is two
  words, string variables are one letter plus `$`.
- Strings in the listings avoid **umlauts** (`HOEHLE`, not `HÖHLE`) because the
  Spectrum character set doesn't have them — same convention as the programs
  in `programs/`.
- Lines are kept within the Spectrum's **32-character** screen width.
- Each sheet has a small **Tasten-Tipp** box with the rubber-keyboard keyword
  keys (`PRINT` on **P**, `IF` on **U**, `THEN` on SYMBOL SHIFT+**G**, …).
