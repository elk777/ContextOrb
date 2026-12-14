#!/usr/bin/env python3
"""ContextOrb Context-Rot Benchmark — Claude family (Concurrency = 1)."""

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
    parser = build_common_argparser("claude", default_mode="cli", default_bloated=140_000)
    args = parser.parse_args()
    stages = [s.strip() for s in args.stages.split(",") if s.strip()]

    if args.mode == "cli":
        model_label = args.model or "claude-cli-default"
        cmd = ["claude", "-p", "--output-format", "text"]
        if args.model:
            cmd.extend(["--model", args.model])

        def invoker(prompt: str):
            return invoke_cli_stdin(cmd, prompt, timeout_s=300)
    else:
        base_url = os.environ.get("CLAUDE_BASE_URL", "")
        api_key = os.environ.get("CLAUDE_API_KEY", "")
        model_label = args.model or os.environ.get("CLAUDE_MODEL", "claude-sonnet-4-6")
        if (not base_url or not api_key) and not args.dry_run:
            sys.exit("Error: set CLAUDE_BASE_URL and CLAUDE_API_KEY (OpenAI-compatible) for --mode api")

        def invoker(prompt: str):
            return invoke_openai_compatible_api(base_url, api_key, model_label, prompt, timeout_s=300)

    run_benchmark(
        provider="claude",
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
