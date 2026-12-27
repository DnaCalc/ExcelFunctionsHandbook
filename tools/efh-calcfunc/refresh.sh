#!/usr/bin/env bash
# Takes the figures of DnaCalc's last nightly comparison with Excel into data/, commits and pushes them.
# Usage: refresh.sh <DnaCalc clone> <measured folder>. DnaCalc's docs/maintenance/RESULTS.md describes the routine.
# The measured folder is what `cargo xtask nightly` leaves: pin, bank.jsonl and corpus/.
# When something here fails, nothing is committed and the site keeps yesterday's figures.
set -euo pipefail
clone=$(realpath "$1")
measured=$(realpath "$2")
cd "$(dirname "$0")/../.."
[ -f "$measured/pin" ] || { echo "no finished comparison in $measured"; exit 0; }
pin=$(cat "$measured/pin")
if grep -q "\"$pin\"" data/calcfunc/pin.json; then
    echo "the figures are already those of $pin"
    exit 0
fi
[ -z "$(git status --porcelain)" ] || { echo "this clone has changes"; exit 1; }
git pull -q --ff-only
source=$(mktemp -d)
undo() {
    git reset -q --hard HEAD && git clean -fdq data content
    git -C "$clone" worktree remove --force "$source" || true
}
trap undo EXIT
git -C "$clone" worktree add -q --detach "$source" "$pin"
python3 tools/efh-calcfunc/regenerate.py --dnacalc "$source" --pin "$pin" \
    --corpus-run "$measured/corpus" --bank-trace "$measured/bank.jsonl"
python3 tools/efh-calcfunc/excel_hangs.py --dnacalc "$source" --commit "$pin"
python3 tools/efh-calcfunc/test_regenerate.py
git add -A data content
git commit -q -m "Take DNA Calc's comparison with Excel at ${pin:0:9}"
git push -q
echo "the figures are those of $pin"
