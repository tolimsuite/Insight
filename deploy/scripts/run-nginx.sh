#!/usr/bin/env bash
set -euo pipefail

/usr/local/bin/wait-for-port.sh 18080 180

: "${INSIGHT_VISUAL_DOMAIN:?INSIGHT_VISUAL_DOMAIN is required}"
: "${INSIGHT_MGT_DOMAIN:?INSIGHT_MGT_DOMAIN is required}"

INSIGHT_HTTPS_REDIRECT_PORT=

case "${INSIGHT_HTTP_ONLY:-false}" in
  true|TRUE|True|1)
    template=/etc/nginx/templates/http.conf.template
    ;;
  *)
    if [[ -s /etc/nginx/certs/fullchain.pem && -s /etc/nginx/certs/privkey.pem ]]; then
      template=/etc/nginx/templates/tls.conf.template
      https_public_port="${INSIGHT_HTTPS_PUBLIC_PORT:-8443}"
      if [[ ! "${https_public_port}" =~ ^[0-9]{1,5}$ ]] ||
        (( 10#${https_public_port} < 1 || 10#${https_public_port} > 65535 )); then
        echo "INSIGHT_HTTPS_PUBLIC_PORT must be a port number between 1 and 65535" >&2
        exit 64
      fi
      if (( 10#${https_public_port} != 443 )); then
        INSIGHT_HTTPS_REDIRECT_PORT=":${https_public_port}"
      fi
    else
      echo "TLS certificates are required under /etc/nginx/certs (fullchain.pem, privkey.pem); set INSIGHT_HTTP_ONLY=true to serve plain HTTP" >&2
      exit 1
    fi
    ;;
esac
export INSIGHT_HTTPS_REDIRECT_PORT

envsubst '${INSIGHT_VISUAL_DOMAIN} ${INSIGHT_MGT_DOMAIN} ${INSIGHT_HTTPS_REDIRECT_PORT}' \
  < "${template}" > /etc/nginx/conf.d/default.conf
nginx -t
exec nginx -g 'daemon off;'
