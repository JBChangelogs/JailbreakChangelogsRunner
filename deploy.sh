set -e
cd "$(dirname "$0")"
. ./deploy.env
rsync -az --delete --exclude target --exclude .git --exclude data --exclude deploy.env ./ "$DEPLOY_HOST:runner/"
ssh "$DEPLOY_HOST" bash -se <<'R'
set -e
cd ~/runner && docker build -q -t runner . 2>&1 | tail -5
mkdir -p ~/runner-data
docker rm -f runner 2>/dev/null || true
docker run -d --name runner --restart unless-stopped --memory 256m --cpus 1 -p 127.0.0.1:8141:8080 -v ~/runner-data:/data runner
sleep 2; docker logs runner
R
