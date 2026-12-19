# Proposal: ParallelHasher with rayon

## Intent

The current duplicate scanning pipeline hashes files sequentially in a nested for-loop (`scan_duplicates.rs:46-62`), creating a CPU bottleneck when processing large directories with many candidates. Hashing is CPU-bound per file, so parallelizing across candidates yields significant speedup on multi-core systems. The existing `ParallelHasher` stub already follows the Decorator Pattern but delegates to the inner hasher without parallelism — it just needs the rayon implementation.

## Scope

### In Scope
- Add `rayon = "1.10"` dependency to `Cargo.toml`
- Implement `ParallelHasher::hash_batch(&self, paths: &[PathBuf]) -> Vec<Result<String, HashError>>` using `rayon::par_iter`
- Update `ScanDuplicatesUseCase` to call `hash_batch` instead of sequential loop
- Wire `--parallel` / `--threads N` CLI option to select ParallelHasher with configurable thread count
- Remove dead duplicate code in `src/infrastructure/sha256_hasher.rs`

### Out of Scope
- I/O parallelism (disk reads are already buffered; rayon helps CPU, not I/O)
- Hash algorithm abstraction beyond SHA256
- Caching or deduplication of hash results

## Capabilities

### New Capabilities
- `parallel-hashing`: Batch parallel file hashing via rayon decorator, configurable thread count

### Modified Capabilities
None — no existing specs to modify.

## Approach

Decorator Pattern (recommended from exploration):

1. `ParallelHasher` wraps an inner `H: Hasher`
2. New `hash_batch` method (not part of `Hasher` trait) collects paths, uses `rayon::iter::IntoParallelIterator::par_iter()` to hash concurrently, returns `Vec<Result<String, HashError>>`
3. Use case updated to call `hash_batch` on a group of files instead of sequential for-loop
4. Thread count configurable via `rayon::ThreadPoolBuilder` when `--threads N` is passed
5. Default: rayon uses `num_cpus` threads

Hasher trait stays unchanged — `hash_batch` is a convenience method on `ParallelHasher` only.

## Affected Areas

| Area | Impact | Description |
|------|--------|-------------|
| `Cargo.toml` | Modified | Add `rayon = "1.10"` |
| `src/infrastructure/mod.rs:127-148` | Modified | Implement `ParallelHasher::hash_batch` with rayon |
| `src/application/scan_duplicates.rs:46-62` | Modified | Replace sequential loop with `hash_batch` call |
| `src/cli/mod.rs` | Modified | Add `--parallel` and `--threads N` options |
| `src/infrastructure/sha256_hasher.rs` | Removed | Delete dead duplicate code |

## Risks

| Risk | Likelihood | Mitigation |
|------|------------|------------|
| rayon thread pool competes with disk I/O | Low | Hashing is CPU-bound per file; parallelism helps when many candidates exist |
| Hash errors in parallel fold lose context | Medium | Use `filter_map` or indexed results to preserve path-error association |
| Thread count misconfiguration | Low | Validate `--threads > 0`, fall back to rayon default |

## Rollback Plan

1. Revert `Cargo.toml` rayon dependency
2. Restore original `ParallelHasher` stub in `infrastructure/mod.rs`
3. Revert `scan_duplicates.rs` to sequential loop
4. Revert CLI changes
5. Re-add `sha256_hasher.rs` if needed

## Dependencies

- `rayon = "1.10"` (new crate dependency)

## Success Criteria

- [ ] ParallelHasher hashes files concurrently across multiple threads
- [ ] `--parallel` flag activates parallel hashing; `--threads N` controls concurrency
- [ ] No regression in correctness — duplicate detection results identical to sequential
- [ ] Dead code removed without breaking existing tests
