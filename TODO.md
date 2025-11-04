# TODO

## Performance Optimization: Replace Disk Polling with File Watcher

### Current Implementation
Currently, the application reloads properties and settings from disk on every Tick event (every 100ms). This works but causes unnecessary I/O overhead.

### Proposed Improvement
Replace the disk polling mechanism with a file system watcher using the `notify` crate.
