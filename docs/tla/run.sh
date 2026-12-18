#!/bin/sh
# Check both design models. EV overrides the checker path.
set -eu

EV=${EV:-/Users/pk/Work/poa/.scratch/everystate/node_modules/.bin/everystate}
DIR=$(dirname "$0")

"$EV" "$DIR/ChatTurnFence.tla"
"$EV" "$DIR/TradeRateGuard.tla"
