ARG DOCKER_HUB_PROXY
# trixie-20261123-slim
FROM ${DOCKER_HUB_PROXY}library/debian@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0

# Use a UTF-8 locale by default
ENV LANG=C.UTF-8

COPY apt.sh /tmp/
RUN /tmp/apt.sh

# Update and upgrade to the latest and greatest
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get upgrade -y

# Additional default config files for users created in this image
COPY skel/ /etc/skel/
RUN  find /etc/skel/ -type d -exec chmod 755 {} +
RUN  find /etc/skel/ -type f -exec chmod 644 {} +

# Add wallet user with same uid as gitlab-runner and
RUN useradd -u 1001 -m -d /wallet -s /bin/bash wallet \
 # make /opt wallet group writable
 && chgrp wallet /opt && chmod g+w /opt

WORKDIR /wallet

# Standard utils
COPY utils.sh /tmp/
RUN /tmp/utils.sh

# Python
COPY python.sh /tmp/
RUN /tmp/python.sh
ENV PATH=${PATH}:/wallet/.local/bin

# Ruby
COPY ruby.sh /tmp/
RUN /tmp/ruby.sh

# Java
COPY java.sh /tmp/
RUN /tmp/java.sh

# Change home dir of root to make image workable as root
RUN sed -i '/^root:/ { s#:/root:#:/wallet:# }' /etc/passwd

# Cleanup
RUN rm -rf /tmp/*

# No `USER wallet` as gitlab-runners are free to choose build path but will honor the USER command.
# This way the build image will also be usable when executed as root on a standard runner.
