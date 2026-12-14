#!/usr/bin/env python3
"""ContextOrb Context-Rot Benchmark — Gemini / Antigravity family (Concurrency = 1)."""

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
    parser = build_common_argparser("gemini", default_mode="cli", default_bloated=140_000)
    parser.add_argument(
        "--cli-backend",
        choices=["claude", "agy"],
        default="claude",
        help="CLI wrapper for Gemini (default: claude via cc-switch mapping, or agy)",
    )
    parser.add_argument(
        "--cli-model",
        default="",
        help="Optional --model flag forwarded to the CLI (e.g. opus / sonnet for claude)",
    )
    args = parser.parse_args()
    stages = [s.strip() for s in args.stages.split(",") if s.strip()]

    if args.mode == "cli":
        if args.cli_backend == "claude":
            model_label = args.model or "gemini-4-carbon"
            cmd = ["claude", "-p", "--output-format", "text"]
            if args.cli_model:
                cmd.extend(["--model", args.cli_model])
        else:
            model_label = args.model or "agy-cli-default"
            cmd = ["agy", "--output-format", "text"]
            if args.cli_model or args.model:
                cmd.extend(["--model", args.cli_model or args.model])
            cmd.extend(["--print", "-"])

        def invoker(prompt: str):
            return invoke_cli_stdin(cmd, prompt, timeout_s=300)
    else:
        base_url = os.environ.get("GEMINI_BASE_URL", "")
        api_key = os.environ.get("GEMINI_API_KEY", "")
        model_label = args.model or os.environ.get("GEMINI_MODEL", "gemini-2.5-pro")
        if (not base_url or not api_key) and not args.dry_run:
            sys.exit("Error: set GEMINI_BASE_URL and GEMINI_API_KEY (OpenAI-compatible) for --mode api")

        def invoker(prompt: str):
            return invoke_openai_compatible_api(base_url, api_key, model_label, prompt, timeout_s=300)

    run_benchmark(
        provider="gemini",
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
