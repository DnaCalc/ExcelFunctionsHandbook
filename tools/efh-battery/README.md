# The fixed input battery

`battery.mjs` gives every Handbook entry the same twelve inputs and writes the answers to
`data/battery/<function_id>.json`. Because the inputs never change, the answers of two functions can
be compared: which ones read the text `"2.5"` as a number, which ones pass `#N/A` on, which ones
return an array.

**These are the answers of DNA Calc's own engine. No Excel was involved.** The engine is the one the
site's examples run on: OneCalc, with CalcFunc's functions, at the DnaCalc commit in
`tools/efh-engine/source.json`. Every file names that commit in `engine_commit`. Its arithmetic is the
same on every machine.

Until commit `fba7b32` these files held the answers of OxFunc, the earlier implementation. Function
pages that cite a battery file name that commit.

## Run

Build the engine as [its README](../efh-engine/README.md) describes, then:

```sh
node tools/efh-battery/battery.mjs           # writes data/battery/
node tools/efh-battery/battery.mjs --check   # runs again and compares; exits 1 on a difference
```

Run it again when `tools/efh-engine/source.json` or the arities in `data/functions/` change.

## The rows

| Row | Every argument is |
|---|---|
| `zero` | `0` |
| `negative-one` | `-1` |
| `empty-string` | `""` |
| `boolean-true` | `TRUE` |
| `empty-range` | a blank cell |
| `error-na` | `#N/A` |
| `max-double` | a cell holding the largest number, 1.7976931348623157E+308 |
| `min-subnormal` | a cell holding the smallest positive number, 4.9406564584124654E-324 |
| `inline-array` | `{1,2;3,4}` |
| `text-numeral` | `"2.5"` |
| `too-few-args` | `1`, with one argument fewer than the function takes |
| `too-many-args` | `1`, with one argument more than the function takes |

The other rows give the smallest number of arguments the function takes, and at least one if it takes
any. Changing a value, a row, the order or the argument count makes a new battery with a new
`battery_id`.

The battery shows edges, not ordinary use: every argument has the same value, and no row holds a plain
positive number with an accepted argument count.

## The outcomes

- `number`: 17 significant digits, and the exact bits in `outcome_bits`. `inf` and `nan` are overflow
  codes, for which the bits are the answer.
- `text`, `boolean`, `error`.
- `array`: rows separated by `;`. A result beyond 32 rows or 16 columns is cut, and says so.
- `refused`: the engine gives a message instead of a value, as Excel does when it does not accept a
  formula, or because it does not calculate that case.
- `no-answer`: the engine stopped, or took more than 20 seconds.
- `not-run`: the battery has no such case, for the reason given. Functions whose answer depends on the
  time, on chance or on something outside the workbook are not run, nor are operators on references.
