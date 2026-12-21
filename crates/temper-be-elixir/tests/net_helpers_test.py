"""Regression tests for the standalone network runner's Linux helper cleanup."""

import os
import sys
import unittest

from net_loopback import adopt_helpers, drain_helpers


@unittest.skipUnless(sys.platform == "linux", "Linux child subreaper")
class HelperCleanup(unittest.TestCase):
    def test_client_status_and_adopted_helper(self):
        adopt_helpers()
        read, write = os.pipe()
        client = os.fork()
        if client == 0:
            os.close(write)
            helper = os.fork()
            if helper == 0:
                # The helper outlives its client until the test closes the pipe.
                os.read(read, 1)
                os._exit(0)
            os._exit(17)

        os.close(read)
        try:
            _, status = os.waitpid(client, 0)
            self.assertEqual(os.waitstatus_to_exitcode(status), 17)
            with self.assertRaises(TimeoutError):
                drain_helpers(timeout=0)
        finally:
            os.close(write)
            drain_helpers()

        with self.assertRaises(ChildProcessError):
            os.waitpid(-1, os.WNOHANG)


if __name__ == "__main__":
    unittest.main()
