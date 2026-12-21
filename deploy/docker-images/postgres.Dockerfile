ARG DOCKER_HUB_PROXY
# 19.0-trixie
FROM ${DOCKER_HUB_PROXY}library/postgres@sha256:ffa9a6909478743bc0d0ad74a0540bba05b2986730665aa4ad8b092ec0422553
COPY postgres-multiple-databases.sh /docker-entrypoint-initdb.d/
