#!/usr/bin/env bash
# Public PlayOK games as a guest (PlayOK's owners' permission, 2026-10-17): --auto seeks an open table,
# otherwise hosts a public one; full engine configuration (tablebases, automatic threads).
set -u
cd /c/Users/gonza/Documents/Proyectos/toguz/python/playok-bot
uv run python playok_bot.py --guest --auto --disclosure-optional --games "${1:-5}" --tc 5m+5s \
  --profile "$LOCALAPPDATA/toguz-playok-guest-profile"
echo "exit $?"
