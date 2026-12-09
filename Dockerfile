# Lyra · Jev-Interaction clone — minimal container for lyra.privseai.com.
# Build:   docker build -t lyra-jev:latest .
# Run:     docker run -d --name lyra-jev --restart unless-stopped -p 8080:8080 lyra-jev:latest
# Cloudflare: point lyra.privseai.com's DNS at this host's :8080 (or front it with Caddy,
# which terminates TLS with a Cloudflare Origin cert and forwards plain HTTP to 8080).
FROM node:20-alpine

ENV NODE_ENV=production \
    PORT=8080 \
    HOST=0.0.0.0

WORKDIR /app

# Install only prod deps for the runtime image.
COPY package.json package-lock.json ./
RUN npm ci --omit=dev --no-audit --no-fund

COPY public ./public
COPY server ./server

EXPOSE 8080

# A small healthcheck against /api/health — handy behind Cloudflare or Docker compose.
HEALTHCHECK --interval=30s --timeout=3s --start-period=10s --retries=3 \
  CMD wget -qO- http://127.0.0.1:8080/api/health >/dev/null || exit 1

USER node
CMD ["node", "server/index.js"]
