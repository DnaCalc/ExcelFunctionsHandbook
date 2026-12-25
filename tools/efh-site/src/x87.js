"use strict";
{
  const form = document.querySelector("[data-x87]");
  const table = form.querySelector("table"), rows = form.querySelector("tbody"), output = form.querySelector("output");
  const { instruction, x: xBox, y: yBox } = form.elements;
  const yRow = form.querySelector("[data-y]");
  const LN2 = Uint8Array.of(0xac, 0x79, 0xcf, 0xd1, 0xf7, 0x17, 0x72, 0xb1, 0xfe, 0x3f);
  const wasmUrl = new URL("x87_models.wasm", document.currentScript.src);
  let loading;
  const load = () => loading ??= fetch(wasmUrl)
    .then(response => { if (!response.ok) throw new Error(response.status); return response.arrayBuffer(); })
    .then(bytes => WebAssembly.instantiate(bytes))
    .then(({ instance }) => instance.exports)
    .catch(error => { loading = undefined; throw error; });

  // Every ordinary cell value fits in the 80 bits unchanged.
  function widen(number) {
    const view = new DataView(new ArrayBuffer(10));
    const bits = new DataView(new ArrayBuffer(8));
    bits.setFloat64(0, number);
    const word = bits.getUint16(0);
    view.setBigUint64(0, 1n << 63n | (bits.getBigUint64(0) & (1n << 52n) - 1n) << 11n, true);
    view.setUint16(8, word & 0x8000 | (word >> 4 & 0x7ff) + 16383 - 1023, true);
    return new Uint8Array(view.buffer);
  }
  function parts(bytes) {
    const view = new DataView(bytes.buffer, bytes.byteOffset, 10);
    const word = view.getUint16(8, true);
    return { negative: word >> 15 === 1, power: (word & 0x7fff) - 16383 - 63, significand: view.getBigUint64(0, true) };
  }
  // significand × 2^power as a decimal of `digits` digits, rounded to nearest.
  function decimal({ negative, power, significand }, digits) {
    let ten = Math.floor((power + 63) * Math.LOG10E * Math.LN2);
    for (;;) {
      const shift = digits - 1 - ten;
      let above = significand << BigInt(Math.max(power, 0)), below = 1n << BigInt(Math.max(-power, 0));
      if (shift >= 0) above *= 10n ** BigInt(shift); else below *= 10n ** BigInt(-shift);
      const text = String((2n * above + below) / (2n * below));
      if (text.length !== digits) { ten += text.length - digits; continue; }
      const sign = negative ? "−" : "";
      if (ten >= 0 && ten < digits - 1) return `${sign}${text.slice(0, ten + 1)}.${text.slice(ten + 1)}`;
      if (ten < 0 && ten >= -5) return `${sign}0.${"0".repeat(-ten - 1)}${text}`;
      return `${sign}${text[0]}.${text.slice(1)}E${ten < 0 ? "−" : "+"}${Math.abs(ten)}`;
    }
  }
  // The nearest number with 53 bits, ties to even; null outside a cell's range.
  function store({ negative, power, significand }) {
    const low = significand & 0x7ffn;
    let kept = significand >> 11n;
    if (low > 0x400n || low === 0x400n && kept & 1n) kept++;
    const value = Number(kept) * 2 ** (power + 11);
    if (power + 63 < -1022 || !Number.isFinite(value)) return null;
    return { value, text: decimal({ negative, power: power + 11, significand: kept }, 17) };
  }
  function number(box) {
    const text = box.value.trim().replace("−", "-");
    const value = Number(text);
    return text && Number.isFinite(value) && Math.abs(value) >= 2 ** -1022 ? value : null;
  }
  function clear(message) { table.hidden = true; rows.replaceChildren(); output.textContent = message; }

  async function compare() {
    const kind = instruction.value;
    const x = number(xBox), y = number(yBox);
    if (x === null || !yRow.hidden && y === null) return clear("Enter ordinary numbers other than 0, such as 121.78 or 1E+15.");
    let library;
    try { library = await load(); } catch { return clear("The calculator could not load. Check your connection and try again."); }
    if (kind !== instruction.value) return;
    const at = library.x87_scratch();
    const memory = new Uint8Array(library.memory.buffer, at, 30);
    const answers = [];
    for (const [model, name] of ["Intel", "AMD", "Correctly rounded"].entries()) {
      memory.set(widen(x), 0);
      memory.set(kind === "ln" ? LN2 : widen(y ?? 1), 10);
      const one = kind === "f2xm1" || kind === "fptan";
      const code = one ? library[`x87_${kind}`](at, model, 0, at + 20) : library[kind === "ln" ? "x87_fyl2x" : `x87_${kind}`](at + 10, at, model, 0, at + 20);
      const biased = new DataView(library.memory.buffer).getUint16(at + 28, true) & 0x7fff;
      if (code !== 0 || biased === 0 || biased === 0x7fff) return clear({ ln: "ln x needs an x above 0, other than 1.", fyl2x: "This needs an x above 0, other than 1.", f2xm1: "F2XM1 takes an x from −1 to 1.", fptan: "FPTAN takes an x below 2^62, about 4.6E+18, in size." }[kind] ?? "The answer is outside the range the library covers.");
      const long = parts(memory.slice(20, 30));
      answers.push({ name, long, exact: decimal(long, 21), cell: store(long) });
    }
    rows.replaceChildren(...answers.map(({ name, exact, cell }) => {
      const row = document.createElement("tr");
      for (const text of [name, exact, cell ? cell.text : "outside a cell's range"]) {
        const box = row.insertCell();
        box.textContent = text;
      }
      return row;
    }));
    table.hidden = false;
    const [intel, amd, rounded] = answers;
    const same = (a, b) => a.long.significand === b.long.significand && a.long.power === b.long.power;
    const gap = intel.long.significand - amd.long.significand;
    const apart = intel.long.power === amd.long.power && (gap === 1n || gap === -1n) ? "are 1 ULP of the 80 bits apart" : "differ in the 80 bits";
    output.textContent = (same(intel, amd) ? "Intel and AMD agree on all 80 bits."
      : intel.cell?.value === amd.cell?.value ? `Intel and AMD ${apart}. Rounded for a cell, they become the same number.`
      : `Intel and AMD ${apart}, and the numbers that a cell keeps differ as well.`)
      + (rounded.cell && amd.cell && Math.abs(rounded.cell.value - amd.cell.value) > 1e-14 * Math.abs(rounded.cell.value) ? " Both are far from the true value, because they use a value of pi with 66 bits." : "");
  }
  const showY = () => { yRow.hidden = !["fyl2x", "fpatan"].includes(instruction.value); };
  instruction.addEventListener("change", () => { showY(); clear(""); });
  for (const box of [xBox, yBox]) box.addEventListener("input", () => clear(""));
  form.addEventListener("submit", event => { event.preventDefault(); compare(); });
  form.querySelectorAll("[data-example]").forEach(button => button.addEventListener("click", () => {
    [instruction.value, xBox.value] = button.dataset.example.split(" ");
    showY();
    compare();
  }));
  showY();
  form.querySelector('[type="submit"]').disabled = false;
}
