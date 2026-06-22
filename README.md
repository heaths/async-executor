# async-executor

This is a proposal for capability-based async executor abstraction.

It centers on a few ideas:

- `Send` and local/non-`Send` task spawning should be distinct capabilities.
- Callers should be able to depend on smaller layers such as `executor::SpawnSend` or `time::Timer` when they do not care which executor model backs them.
- Time abstractions should work for runtimes whose timers are not `Send`.
- File system and networking should start with a small, example-oriented surface instead of pretending every backend has the same IO model.
