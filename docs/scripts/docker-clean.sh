#!/usr/bin/env bash
# Removes TableMan's Docker footprint: containers, networks, built images, the base images
# TableMan uses, and TableMan's build cache. Your restaurant data in workspace/data is a folder in
# this project and is not touched. Images that another container is using are kept.
set -uo pipefail
cd "$(dirname "$0")/../.."

for project in tableman; do
  docker compose -p "$project" -f compose.yaml down --remove-orphans --rmi local >/dev/null 2>&1
done

for image in node:22-alpine rust:1-slim debian:bookworm-slim; do
  if docker image inspect "$image" >/dev/null 2>&1; then
    docker rmi "$image" >/dev/null 2>&1 && echo "removed image $image" || echo "kept image $image (in use by another container)"
  fi
done

# Build cache records from TableMan's Dockerfiles, which mark every step with /tableman paths or
# TABLEMAN_BUILD. Generic steps are not matched, so other projects' cache is left alone.
# Also the download records of the base images removed above, since those images are gone anyway.
pattern='TABLEMAN_BUILD=|/tableman/|pulled from docker.io/library/(node:22-alpine|rust:1-slim|debian:bookworm-slim)@'
count=0
# A record can only go once the records built on top of it are gone, so repeat until nothing changes.
for _ in 1 2 3 4 5; do
  ids=$(docker buildx du --verbose 2>/dev/null | awk -v p="$pattern" '
    /^ID:/ {id=$2} /^Description:/ {sub(/^Description:[ \t]*/, ""); if ($0 ~ p) print id}' | sort -u)
  [[ -z "$ids" ]] && break
  before=$count
  for id in $ids; do docker builder prune -f --filter "id=$id" >/dev/null 2>&1 && count=$((count + 1)); done
  [[ $count -eq $before ]] && break
done
echo "removed $count TableMan build cache records"
