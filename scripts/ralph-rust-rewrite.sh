#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

AGENT="${RALPH_AGENT:-opencode}"
MODEL="${RALPH_MODEL:-}"
MAX_ITERATIONS="${RALPH_MAX_ITERATIONS:-30}"
MIN_ITERATIONS="${RALPH_MIN_ITERATIONS:-1}"
EXTRA_ARGS=()

usage() {
  cat <<'EOF'
Usage: ./scripts/ralph-rust-rewrite.sh [options] [-- extra ralph-rs args]

Options:
  --agent NAME           Agent to use (default: env RALPH_AGENT or opencode)
  --model NAME           Model to use (default: env RALPH_MODEL)
  --max-iterations N     Max loop iterations (default: env RALPH_MAX_ITERATIONS or 30)
  --min-iterations N     Min loop iterations (default: env RALPH_MIN_ITERATIONS or 1)
  -h, --help             Show this help

Examples:
  ./scripts/ralph-rust-rewrite.sh
  ./scripts/ralph-rust-rewrite.sh --agent codex --model gpt-5-codex --max-iterations 50
  ./scripts/ralph-rust-rewrite.sh -- --no-commit
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --agent)
      AGENT="$2"
      shift 2
      ;;
    --model)
      MODEL="$2"
      shift 2
      ;;
    --max-iterations)
      MAX_ITERATIONS="$2"
      shift 2
      ;;
    --min-iterations)
      MIN_ITERATIONS="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    --)
      shift
      EXTRA_ARGS=("$@")
      break
      ;;
    *)
      printf 'Unknown option: %s\n\n' "$1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

cd "${PROJECT_ROOT}"

COMMAND=(
  ralph-rs
  "Read prompts/features.json for the acceptance checklist. Rewrite open-ralph-wiggum in Rust inside this project. Keep modules well split by responsibility, keep docs current, and add clear Rust doc comments plus targeted inline comments. Prefer satisfying the growing Rust test suite so the workflow is mostly driven by Ralph plus tests instead of manual interaction. Run verification commands as you make progress."
  --agent "${AGENT}"
  --tasks
  --min-iterations "${MIN_ITERATIONS}"
  --max-iterations "${MAX_ITERATIONS}"
  --prompt-file "${PROJECT_ROOT}/prompts/rust-rewrite-prd.md"
  --prompt-template "${PROJECT_ROOT}/prompts/rust-rewrite-template.md"
)

if [[ -n "${MODEL}" ]]; then
  COMMAND+=(--model "${MODEL}")
fi

if [[ ${#EXTRA_ARGS[@]} -gt 0 ]]; then
  COMMAND+=("${EXTRA_ARGS[@]}")
fi

printf 'Starting Ralph in %s\n' "${PROJECT_ROOT}"
printf 'Agent: %s\n' "${AGENT}"
if [[ -n "${MODEL}" ]]; then
  printf 'Model: %s\n' "${MODEL}"
fi
printf 'Iterations: min=%s max=%s\n' "${MIN_ITERATIONS}" "${MAX_ITERATIONS}"

"${COMMAND[@]}"
