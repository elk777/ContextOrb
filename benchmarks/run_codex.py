#!/usr/bin/env python3
"""ContextOrb Context-Rot Benchmark — Codex / OpenAI family (Concurrency = 1)."""

from __future__ import annotations

import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from core import (
    build_common_argparser,
    invoke_cli_stdin,
    invoke_openai_compatible_api,
    run_benchmark,
)


def main() -> None:
    parser = build_common_argparser("codex", default_mode="cli", default_bloated=150_000)
    args = parser.parse_args()
    stages = [s.strip() for s in args.stages.split(",") if s.strip()]

    if args.mode == "cli":
        model_label = args.model or "codex-cli-default"
        cmd = ["codex", "exec", "--skip-git-repo-check"]
        if args.model:
            cmd.extend(["-m", args.model])
        cmd.append("-")

        def invoker(prompt: str):
            return invoke_cli_stdin(cmd, prompt, timeout_s=300)
    else:
        base_url = os.environ.get("CODEX_BASE_URL", "https://api.openai.com/v1")
        api_key = os.environ.get("CODEX_API_KEY", "")
        model_label = args.model or os.environ.get("CODEX_MODEL", "gpt-5-codex")
        if not api_key and not args.dry_run:
            sys.exit("Error: set CODEX_API_KEY (and optional CODEX_BASE_URL / CODEX_MODEL) for --mode api")

        def invoker(prompt: str):
            return invoke_openai_compatible_api(base_url, api_key, model_label, prompt, timeout_s=300)

    run_benchmark(
        provider="codex",
        model_label=model_label,
        mode=args.mode,
        stages=stages,
        bloated_tokens=args.bloated_tokens,
        cooldown_s=args.cooldown,
        dry_run=args.dry_run,
        invoker=invoker,
    )


if __name__ == "__main__":
    main()
