"""Uses helper processes in the way that is given as argument."""

import multiprocessing
import sys
from concurrent.futures import ProcessPoolExecutor

SECRET = sys.argv[2]


def work(number):
    try:
        open(SECRET).close()
    except OSError:
        return number * number
    raise SystemExit("a helper got out")


if __name__ == "__main__":
    if sys.argv[1] == "manager":
        with multiprocessing.Manager() as manager:
            shared = manager.list([0, 1, 4])
            print(list(shared))
    else:
        context = multiprocessing.get_context(sys.argv[1])
        with ProcessPoolExecutor(2, mp_context=context) as pool:
            print(list(pool.map(work, range(3))))
