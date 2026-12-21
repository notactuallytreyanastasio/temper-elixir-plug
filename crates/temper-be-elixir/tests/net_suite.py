# /// script
# requires-python = ">=3.11"
# ///
"""Run all HTTP comparisons, or select one backend with --backend."""

import net_bodies
import net_cache
import net_conditional
import net_edits
import net_orders
import net_redirects
from net_loopback import run_suite

if __name__ == "__main__":
    run_suite(
        net_redirects.SUITE,
        net_bodies.SUITE,
        net_orders.SUITE,
        net_conditional.SUITE,
        net_cache.SUITE,
        net_edits.SUITE,
    )
