# Stand-in for the Proxmox LXC: Debian 13 with systemd as PID 1.
FROM debian:trixie
RUN apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends systemd systemd-sysv curl ca-certificates procps >/dev/null \
 && rm -rf /var/lib/apt/lists/*
STOPSIGNAL SIGRTMIN+3
CMD ["/sbin/init"]
