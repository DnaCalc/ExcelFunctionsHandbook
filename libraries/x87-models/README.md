# x87-models

Four x87 instructions in software, answering as an Intel or as an AMD processor does.

The x87 is the part of a PC processor that calculates with 80-bit numbers. It has single instructions for logarithms, powers of 2, tangents and arctangents, and Intel's and AMD's processors sometimes give answers for them that are one ULP apart, a ULP (unit in the last place) being the gap between two neighbouring numbers. One ULP can grow in later calculations, so it matters which maker's answer you start from. Use this library to get either maker's answer on any machine: to reproduce a result from another computer, or to give the same answers everywhere.

The page [The x87: where Intel and AMD differ](https://handbook.dnacalc.com/x87/index.html) in the Handbook of Excel Functions explains the background.

| Function | Instruction | Calculates | Operands |
|---|---|---|---|
| `f2xm1(x)` | F2XM1 | 2^x - 1 | x from -1 to 1; a larger x comes back unchanged, as from the processor |
| `fyl2x(y, x)` | FYL2X | y · log2(x) | x above 0; below it the answer is a NaN |
| `fpatan(y, x)` | FPATAN | the angle of the point (x, y) | any |
| `fptan(x)` | FPTAN | tan x | x below 2^63 in size |

## Rust

Not on crates.io. Take it from this folder:

```toml
x87-models = { git = "https://github.com/DnaCalc/ExcelFunctionsHandbook" }
```

```rust
use x87_models::{F80, Model, Rounding, fyl2x};

// ln x is ln 2 times log2(x). FLDLN2 loads this value of ln 2.
let ln2 = F80::from_parts(0x3ffe, 0xb172_17f7_d1cf_79ac);
let x = F80::from_f64(121.78);
let intel = fyl2x(ln2, x, Model::Intel, Rounding::Nearest).unwrap();
let amd = fyl2x(ln2, x, Model::Amd, Rounding::Nearest).unwrap();
assert_eq!(intel.to_f64(), 4.8022161381804276);
assert_eq!(amd.to_f64(), 4.8022161381804285);
```

Zeros, infinities, NaNs, invalid encodings and subnormal numbers get the processor's answer too. A call returns `Err(NotModelled)` where the processor gives no answer, which is FPTAN from 2^63 on, and where `Model::Rounded` has no value to offer.

## C

`cargo build --release` makes a static and a shared library in `target/release`. The header is [include/x87_models.h](include/x87_models.h).

```c
long double x = 0.5L, result;
if (x87_f2xm1(&x, X87_AMD, X87_NEAREST, &result) == X87_OK) { /* ... */ }
```

## How close the models are

**AMD: no known difference.** On random numbers: 75,497,472 comparisons each for F2XM1, FPATAN and FPTAN, and 12,582,912 for FYL2X, without a difference. On the hardest numbers, chosen because several inner roundings are close at once: 98,982 numbers in four roundings, also without a difference. That search had found 449 numbers on which an earlier version of F2XM1 was wrong, always by one unit in the last place of the 80 bits. It is repaired.

**Intel: no known difference.** Results that differ from an Intel processor (family 6, model 106), of 4,000,000 on each line: a million numbers, each rounded four ways.

<!-- counts -->
| Instruction and numbers | Intel model | AMD model | Correctly rounded value |
|---|---:|---:|---:|
| F2XM1, 2^-20 to 1 | 0 | 365,830 | 376,986 |
| FYL2X, any size | 0 | 251,410 | 251,344 |
| FYL2X, 7/8 to 9/8 | 0 | 699,322 | 672,300 |
| FPATAN, all quadrants | 0 | 68,207 | 108,702 |
| FPTAN, 2^-20 to pi/4 | 0 | 211,050 | 191,918 |
| FPTAN, 1 to 2^40 | 0 | 222,880 | 3,751,806 |
<!-- end of counts -->

**Special numbers.** We listed every zero, infinity, NaN, invalid encoding, smallest, largest and edge number, took them singly and in all pairs, and added random subnormal numbers and random results at both ends of the range: 76,848 answers from each maker.

| | Intel model | AMD model |
|---|---:|---:|
| Special numbers that differ from the maker's processor | 0 | 0 |

The answers are in [tests/answers](tests/answers), the AMD ones from two processors of family 23, and `cargo test` compares with them. `cargo run --release --example special` asks your own processor.

Random numbers rarely hit the hardest places, so for Intel we also searched for numbers where several inner roundings are close at once. That search had found differences in earlier versions, which are repaired; on this version it gave none on 132,974 such numbers. None of this is a proof.

Run the comparison on your own computer, in about half a minute:

```sh
cargo run --release --example compare 1000000 20261229
```

The Intel counts are for the models as they stand at the commit in `src/soft87.commit`.

`Model::Rounded` is no processor's answer. It is the mathematical value rounded once, for comparison.

## Where the models come from

They were worked out by running the instructions and studying the answers, with the makers' public manuals and papers as a source of ideas. They are a reconstruction: a processor may reach the same answer by other steps. The page above says what else we read, and what we stayed away from.

`src/soft87.rs` is a copy. Its source is DNA Calc's calculation library, where the models are developed and tested, so change it there. `tools/efh-x87` copies it here and rebuilds `web/x87_models.wasm`, which the Handbook's page runs.

MIT licence, copyright DNA Kode: [LICENSE.md](../../LICENSE.md).
