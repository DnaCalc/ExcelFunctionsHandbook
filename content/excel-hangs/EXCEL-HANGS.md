# Formulas that hang or crash Excel

A few formulas keep Excel calculating without ever giving an answer, and a few end the Excel process. We meet them while we compare DNA Calc's functions with Excel, millions of questions at a time. This page describes the cases we have on record: what sets it off, what close neighbours do, how to stay clear of it, and how sure we are.

Nearly all of them need unusual input, such as a count of 1E+300. The ones an ordinary workbook could meet are a [FORECAST.ETS](../functions/FUNC.FORECAST.ETS.md) target that comes out below 0, a [POISSON.DIST](../functions/FUNC.POISSON.DIST.md) with a negative mean, a [PIVOTBY](../functions/FUNC.PIVOTBY.md) without values, a [REGEXREPLACE](../functions/FUNC.REGEXREPLACE.md) that makes a very long text, and [UNIQUE](../functions/FUNC.UNIQUE.md) or [SORTBY](../functions/FUNC.SORTBY.md) over data with error values in it.

DNA Calc does not copy any of this. It gives an answer or an error at once.

## If a workbook hangs when you open it

1. End Excel in Task Manager if it doesn't come back.
2. Start Excel with an empty workbook and choose Formulas, Calculation Options, Manual. In File, Options, Formulas, also clear "Recalculate workbook before saving".
3. Open the workbook in that same Excel. It keeps the manual setting, so the formula isn't calculated on opening.
4. Change the formula, or the cell it reads, and set calculation back to Automatic.

The Esc key, which stops an ordinary long calculation, had no effect on the one case we tried it on, [GAMMA.DIST](#gamma-dist-stalled-step).

## How sure we are

Something in our own setup could cause such a failure, so we say what each reading rests on.

- **The computer.** Every reading so far comes from one Windows PC with an AMD Ryzen 7 4800H processor, one installation of Microsoft 365 Excel (version 16.0, 64-bit) and South African English settings. No case has been repeated on another machine.
- **Our service.** Most questions were put to Excel by a program. We have begun to type the cases into a plain Excel, in safe mode and without add-ins. PIVOTBY, REGEXREPLACE and SORTBY ended that Excel too, SORTBY in most runs but not in all. FORECAST.ETS, GAMMA.DIST, POISSON.DIST and BETA.DIST gave it no answer in five minutes. RANDARRAY answered there at once, so its case may come from our service. UNIQUE hasn't failed there.
- **Load on the machine.** A busy PC can make a quick formula look stuck. Four of the first five hangs that our fuzzer reported were of this kind. A case is now asked again alone, and an easy question must be answered quickly before and after it.
- **A message box.** Excel can stop at a box such as "Excel ran out of resources while attempting to calculate one or more formulas". A program that waits for an answer then sees the same as in a hang, but Excel is idle. Two of our finds turned out to be this and are not listed. So a case that only our service has met stands [under its own heading](#service-only) until we have typed it into a plain Excel.
- **Our waiting.** Our service once waited for a cell that Excel had already given up on, and called that a hang. See [the array that is not calculated](#not-calculated).
- **Our own faults.** Errors inside our service were once listed as Excel crashes, for GETPIVOTDATA and WEEKNUM among others. Those are not on this page.
- **What Windows recorded.** For the four crashes, Windows wrote down that EXCEL.EXE ended, with an error code, at the moments when we asked. So Excel itself failed, and not only our connection to it. PIVOTBY, REGEXREPLACE and SORTBY need nothing but Excel. UNIQUE has ended it only when a program put the question. UNIQUE and SORTBY can give a right answer first and end Excel on the same formula later.

*Repeated* below means that Excel failed on the case each time it was asked alone, or on several questions of the same pattern. *Preliminary* means that we have seen it only once or in passing, or that a plain Excel answered it, and that our setup may still be the cause.

"No answer" always means no answer within the time we waited. In a plain Excel that was five minutes with a processor core busy. Most of these are probably loops that never end, but only a longer wait or a reason in the arithmetic can show that. Likely causes are our inference from which inputs fail and which don't. We have not looked inside Excel.

## Across versions

Each case keeps a reading for every Excel version it was asked on, so a later version that repairs one, or breaks another, will show here. Two versions are on record so far, builds 20527 and 20625. Two cases, POISSON with a very large count and COMBIN with hundreds of millions chosen, were met on both.

## Crashes

For the cases that end Excel we describe the pattern and leave out the exact formula and cells. If you have seen one of these, or any other formula that hangs or crashes Excel, we would like to hear of it, above all with your Excel version: use the [contribution form](https://handbook.dnacalc.com/contribute/index.html).
