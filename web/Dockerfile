# Frontend image (SETUP-PREREQUISITES §3.6): node slim build stage -> nginx
# serving the static bundle. nginx also reverse-proxies /api/ to the api
# container over the compose network; the api port is NOT published to the host.
FROM node:slim AS build
WORKDIR /app
COPY package*.json ./
RUN npm ci
COPY . .
RUN npm run build

FROM nginx:alpine
COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /app/dist /usr/share/nginx/html
EXPOSE 80